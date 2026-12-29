//! The objects of the classes of the program and of the prelude: their
//! fields, their identities, and the ones that `_start` makes.

use std::collections::HashMap;

use wasm_encoder::{BlockType, ConstExpr, ValType};

use super::str::Text;
use super::{Helper, Reprs, UNIFORM, non_null, uniform, zero};
use crate::emit::layout::HeaderField;
use crate::emit::module::{FuncIdx, FuncState, GlobalIdx, Ins, Label, ModuleState, TypeIdx};
use crate::emit::runtime::exc::{STRUCT, close_guard};
use crate::ir::{self, ClassId, FieldId, Literal, Number, Rep, UserClass};

/// How an optional field of a rep shows that it has no value.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::emit) enum Absence {
    /// A flag beside the field, because each value of its type may be a
    /// value of the rep.
    Flag,
    /// Null, for a rep whose values are never null.
    Null,
    /// The number of [`super::IntRepr::absent`].
    Int,
    /// An `i32` that is no `bool`.
    Bool,
    /// An object that nothing else holds.
    Sentinel,
}

/// How an optional field of `rep` shows that it has no value.
pub(in crate::emit) fn absence(rep: Rep) -> Absence {
    match rep {
        Rep::Float | Rep::I64 | Rep::I32 | Rep::Array(_) | Rep::Func(_) => Absence::Flag,
        Rep::Str | Rep::Object(_) => Absence::Null,
        Rep::Int => Absence::Int,
        Rep::Bool => Absence::Bool,
        Rep::StrOrNone | Rep::Integer | Rep::Uniform | Rep::ObjectOrNone(_) => Absence::Sentinel,
        Rep::None => unreachable!("an optional field of None"),
    }
}

/// The value of the place of an optional field without a flag that shows
/// that the field has no value, which no value of its rep is.
#[derive(Clone, Copy)]
pub(super) enum Absent {
    Null,
    I32(i32),
    /// The object that the global holds.
    Sentinel(GlobalIdx),
}

/// A place of the struct of a class, of a field or of its flag.
#[derive(Clone, Copy)]
pub(super) struct FieldPlace {
    pub ty: ValType,
    /// `None` for a flag, for a field with a flag beside it, and for a
    /// field that is not optional.
    pub absent: Option<Absent>,
}

impl Reprs {
    /// Gives the place of each optional field without a flag how it shows
    /// that the field has no value.
    pub(super) fn mark_absent(&mut self, m: &mut ModuleState, classes: &[UserClass]) {
        let mut sentinels = HashMap::new();
        for (class, i) in classes.iter().zip(0..) {
            let id = ClassId::new(i);
            let optional = (class.fields.iter().enumerate()).filter(|(_, field)| field.optional);
            for (field, &ir::Field { rep, .. }) in optional {
                let field = FieldId::new(field);
                let absent = match absence(rep) {
                    Absence::Flag => continue,
                    Absence::Null => Absent::Null,
                    Absence::Int => Absent::I32(self.int.absent()),
                    // `False` and `True` are 0 and 1.
                    Absence::Bool => Absent::I32(2),
                    Absence::Sentinel => {
                        let ty = self.local_type(rep).expect("a field has a value");
                        Absent::Sentinel(
                            *sentinels.entry(ty).or_insert_with(|| self.sentinel(m, rep)),
                        )
                    }
                };
                let slot = self.layout.slot(id, field).expect("a field with a value");
                self.place_mut(id, slot).absent = Some(absent);
            }
        }
    }

    /// A global that holds a new value of `rep`, a rep of a reference whose
    /// values may be null, which `_start` makes.
    fn sentinel(&mut self, m: &mut ModuleState, rep: Rep) -> GlobalIdx {
        let ty = self.local_type(rep).expect("a field has a value");
        let global = m.global(ty, &ConstExpr::ref_null(self.null_type(rep)));
        let str = self.str.type_index();
        let mut ins = m.init_value();
        match rep {
            Rep::StrOrNone => {
                ins.array_new_fixed(str, 0);
            }
            // No class has the id -1.
            Rep::Uniform | Rep::Integer => {
                self.header(&mut ins, None);
                ins.struct_new(self.layout.root());
            }
            Rep::ObjectOrNone(class) => {
                self.header(&mut ins, Some(class));
                for place in self.places.get(class.index()).expect("a class") {
                    zero(&mut ins, place.ty, str);
                }
                ins.struct_new(self.layout.exact(class));
            }
            rep => unreachable!("a sentinel of {rep:?}"),
        }
        ins.global_set(global);
        global
    }

    /// The global of an object of `class` with the literals of `fields`,
    /// which `_start` makes. A `str` is not a constant expression, so the
    /// global is mutable and starts as null.
    pub(super) fn member_global(
        &mut self,
        m: &mut ModuleState,
        class: ClassId,
        fields: &[Literal],
    ) -> GlobalIdx {
        let ty = self.layout.class(class);
        let global = m.global(ty.ref_to(true), &ConstExpr::ref_null(ty.heap_type()));
        let mut texts = Vec::new();
        for field in fields {
            self.literal_texts(m, field, &mut texts);
        }
        let mut ins = m.init_value();
        self.object_literal(&mut ins, class, fields, &mut texts.into_iter());
        ins.global_set(global);
        global
    }

    /// Adds each `str` of `literal` to `texts`, in the order of the items of
    /// a tuple, and makes the box of each boxed literal.
    fn literal_texts(&mut self, m: &mut ModuleState, literal: &Literal, texts: &mut Vec<Text>) {
        match literal {
            Literal::Str(text) => texts.push(self.str.literal_text(m, text)),
            Literal::Own(text) => texts.push(self.str.own_text(m, text)),
            Literal::Tuple(_, items) => {
                for item in items {
                    self.literal_texts(m, item, texts);
                }
            }
            Literal::Boxed(number) => self.uniform.prepare_box(m, number.rep()),
            Literal::Int(_)
            | Literal::BigInt(_)
            | Literal::Float(_)
            | Literal::Bool(_)
            | Literal::Unset(_)
            | Literal::ClassId { .. } => {}
        }
    }

    /// Pushes a new object of `class` with the values of `fields`, whose
    /// `str`s are in `texts`, in order.
    fn object_literal(
        &self,
        ins: &mut Ins,
        class: ClassId,
        fields: &[Literal],
        texts: &mut impl Iterator<Item = Text>,
    ) {
        self.header(ins, Some(class));
        for field in fields {
            self.literal(ins, field, texts);
        }
        ins.struct_new(self.layout.exact(class));
    }

    /// Pushes the value of `literal`, whose `str`s are in `texts`, in
    /// order.
    fn literal(&self, ins: &mut Ins, literal: &Literal, texts: &mut impl Iterator<Item = Text>) {
        match literal {
            Literal::Int(value) => {
                ins.i32_const(*value);
                self.uniform.box_int(ins);
            }
            Literal::BigInt(value) => {
                let (number, digits) = value.value.fields();
                self.header(ins, Some(value.class));
                ins.i64_const(number);
                for digit in digits {
                    ins.i32_const(digit.cast_signed());
                }
                let count = u32::try_from(digits.len()).expect("a limit of the digits");
                ins.array_new_fixed(self.array_type(value.array), count);
                ins.struct_new(self.layout.exact(value.class));
            }
            Literal::ClassId { class, last } => {
                let id = self.layout.class_id(*class, *last);
                self.int.init_literal(ins, id);
            }
            Literal::Float(value) => {
                ins.f64_const((*value).into());
            }
            Literal::Bool(value) => {
                ins.i32_const(i32::from(*value));
            }
            Literal::Str(_) | Literal::Own(_) => {
                let text = texts.next().expect("the text");
                self.str.push_text(ins, text);
            }
            Literal::Tuple(tuple, items) => self.object_literal(ins, *tuple, items, texts),
            Literal::Boxed(number) => match *number {
                Number::Float(value) => {
                    ins.f64_const(value.into());
                    self.uniform.box_prepared_float(ins);
                }
                Number::Bool(value) => {
                    ins.global_get(self.uniform.bool_global(value));
                }
            },
            Literal::Unset(rep) => self.push_zero(ins, *rep),
        }
    }

    /// Pops an object of `class` and pushes its field at `field`. A field
    /// has the type of a value of its rep, and a field of `None` pushes
    /// nothing.
    pub fn field(&self, f: &mut FuncState, class: ClassId, field: FieldId, rep: Rep) {
        let Some(slot) = self.layout.slot(class, field) else {
            f.ins().drop();
            return;
        };
        f.ins().struct_get(self.class(class), slot);
        if self.layout.unset(class) {
            non_null(f, rep);
        }
    }

    /// Pushes the id of `class` and the identity that a new object has,
    /// which a new object of `class` takes before its fields.
    pub fn push_class_id(&self, f: &mut FuncState, class: ClassId) {
        self.header(&mut f.ins(), Some(class));
    }

    /// Pops an object of `rep`, an object or a uniform value that holds an
    /// object, and pushes its identity as an `int`.
    pub fn identity(&mut self, m: &mut ModuleState, f: &mut FuncState, rep: Rep) {
        let root = match rep {
            Rep::Object(class) if !self.layout.has_identity(None) => {
                Some(self.layout.root_of(class))
            }
            Rep::Object(_) => None,
            Rep::Uniform => {
                f.ins().ref_cast(self.layout.root().heap_type(), false);
                None
            }
            rep => unreachable!("the identity of {rep:?}"),
        };
        let func = match self.identities.get(&root) {
            Some(func) => *func,
            None => {
                let object = match root {
                    Some(class) => self.layout.class(class),
                    None => self.layout.root(),
                };
                let func = self.add_identity(
                    m,
                    object,
                    self.layout.header_place(root, HeaderField::Identity),
                );
                self.identities.insert(root, func);
                func
            }
        };
        f.ins().call(func);
    }

    /// The function that gives the identity in `field` of a value of the
    /// struct `ty`, an object or a function. The global holds the last
    /// number given, which every such function shares, and the check of an
    /// `int` stops the program at a number outside 31 bits, which would not
    /// fit in the result.
    pub(super) fn add_identity(
        &mut self,
        m: &mut ModuleState,
        object: TypeIdx,
        field: u32,
    ) -> FuncIdx {
        let last = *self
            .identity_last
            .get_or_insert_with(|| m.global(ValType::I32, &ConstExpr::i32_const(0)));
        let ty = m.func_type(&[object.ref_to(true)], &[self.int_type()]);
        let mut f = FuncState::new(1);
        let value = f.param(0);
        let number = f.local(ValType::I32);
        f.ins()
            .local_get(value)
            .struct_get(object, field)
            .local_tee(number);
        f.if_(BlockType::Empty);
        f.ins().local_get(number);
        self.int.small_as_int(&mut f);
        f.ins().return_();
        f.end();
        f.ins()
            .global_get(last)
            .i64_extend_i32_u()
            .i64_const(1)
            .i64_add();
        self.int.i64_as_int(&mut f);
        self.int.as_i32(&mut f);
        f.ins()
            .local_tee(number)
            .global_set(last)
            .local_get(value)
            .local_get(number)
            .struct_set(object, field)
            .local_get(number);
        self.int.small_as_int(&mut f);
        m.add_func(ty, f.finish())
    }

    /// Pushes the fields before the fields of the class of a new object of
    /// `class`, or of the root with the id -1 when `class` is `None`. The
    /// object has no identity until the program asks for it.
    fn header(&self, ins: &mut Ins, class: Option<ClassId>) {
        for field in self.layout.header_fields(class) {
            match field {
                HeaderField::Class => {
                    ins.i32_const(class.map_or(-1, |class| self.layout.id(class)))
                }
                HeaderField::Identity | HeaderField::Suppress => ins.i32_const(0),
                HeaderField::Traceback => ins.ref_null(self.layout.frame().heap_type()),
                HeaderField::Context | HeaderField::Cause => ins.ref_null(STRUCT),
                HeaderField::Hint => ins.ref_null(uniform::EQ),
            };
        }
    }

    /// Pops the id of `class` and a value for each field of `class`, and
    /// pushes a new object of `class` with them. A value of each rep is a
    /// value of its field.
    pub fn new_object(&self, f: &mut FuncState, class: ClassId) {
        f.ins().struct_new(self.layout.exact(class));
    }

    /// Pushes a new object of `class` whose fields have no value, which are
    /// the null or the zero of their types.
    pub fn empty_object(&self, f: &mut FuncState, class: ClassId) {
        self.push_class_id(f, class);
        for place in self.places.get(class.index()).expect("a class") {
            self.push_absent(f, *place);
        }
        f.ins().struct_new(self.layout.exact(class));
    }

    /// Pushes the value of `place` that shows that it has no value, or the
    /// null or the zero of its type when it does not show it.
    fn push_absent(&self, f: &mut FuncState, place: FieldPlace) {
        match place.absent {
            Some(Absent::I32(value)) => {
                f.ins().i32_const(value);
            }
            Some(Absent::Sentinel(sentinel)) => {
                f.ins().global_get(sentinel);
            }
            Some(Absent::Null) | None => {
                zero(&mut f.ins(), place.ty, self.str.type_index());
            }
        }
    }

    /// Pops an object of `class` and a value of the field at `field`, and
    /// sets the field to the value, and its flag when it has one.
    pub fn set_field(&self, f: &mut FuncState, class: ClassId, field: FieldId) {
        let slot = self
            .layout
            .slot(class, field)
            .expect("an assigned field has a value");
        let ty = self.class(class);
        let Some(flag) = self.layout.flag(class, field) else {
            f.ins().struct_set(ty, slot);
            return;
        };
        let value = f.temp(self.place(class, slot).ty);
        let object = f.temp(ty.ref_to(true));
        f.ins()
            .local_set(value)
            .local_tee(object)
            .local_get(value)
            .struct_set(ty, slot)
            .local_get(object)
            .i32_const(1)
            .struct_set(ty, flag);
        f.free(object);
        f.free(value);
    }

    /// Pops an object of `class` and takes the value of its field at
    /// `field`, an optional field. A field with a flag drops its value too,
    /// so the object keeps no reference alive.
    pub fn clear_field(&self, f: &mut FuncState, class: ClassId, field: FieldId) {
        let slot = self
            .layout
            .slot(class, field)
            .expect("an optional field has a value");
        let ty = self.class(class);
        let place = *self.place(class, slot);
        let Some(flag) = self.layout.flag(class, field) else {
            self.push_absent(f, place);
            f.ins().struct_set(ty, slot);
            return;
        };
        let object = f.temp(ty.ref_to(true));
        f.ins().local_tee(object);
        self.push_absent(f, place);
        f.ins()
            .struct_set(ty, slot)
            .local_get(object)
            .i32_const(0)
            .struct_set(ty, flag);
        f.free(object);
    }

    /// Pops an object of `class` and pushes whether its field at `field`,
    /// an optional field, has a value.
    pub fn has_value(&self, f: &mut FuncState, class: ClassId, field: FieldId) {
        let ty = self.class(class);
        if let Some(flag) = self.layout.flag(class, field) {
            f.ins().struct_get(ty, flag);
            return;
        }
        let slot = self
            .layout
            .slot(class, field)
            .expect("an optional field without a flag has a value");
        let absent = (self.place(class, slot).absent).expect("an optional field");
        f.ins().struct_get(ty, slot);
        match absent {
            Absent::Null => {
                f.ins().ref_is_null().i32_eqz();
            }
            Absent::I32(value) => {
                f.ins().i32_const(value).i32_ne();
            }
            Absent::Sentinel(sentinel) => {
                f.ins().global_get(sentinel).ref_eq().i32_eqz();
            }
        }
    }

    /// The place `slot` of the struct of `class`, which counts the fields of
    /// the header.
    fn place(&self, class: ClassId, slot: u32) -> &FieldPlace {
        let place = (slot - self.layout.header(class)) as usize;
        (self.places.get(class.index()))
            .and_then(|places| places.get(place))
            .expect("a place of the struct")
    }

    /// [`Self::place`], to change.
    fn place_mut(&mut self, class: ClassId, slot: u32) -> &mut FieldPlace {
        let place = (slot - self.layout.header(class)) as usize;
        (self.places.get_mut(class.index()))
            .and_then(|places| places.get_mut(place))
            .expect("a place of the struct")
    }

    /// The node and the top of the stack of the objects whose `repr` runs.
    fn repr_stack(&self) -> (TypeIdx, GlobalIdx) {
        self.repr_stack.expect("a class that guards its repr")
    }

    /// Pops an object and pushes whether its `repr` runs, as an `i32`.
    pub fn in_repr(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        let func = self.helper(m, Helper::InRepr);
        f.ins().call(func);
    }

    /// Defines the function that looks for its object in the stack of the
    /// objects whose `repr` runs.
    pub(super) fn add_in_repr(&self, m: &mut ModuleState) -> FuncIdx {
        let (node, top) = self.repr_stack();
        let ty = m.func_type(&[UNIFORM], &[ValType::I32]);
        let mut f = FuncState::new(1);
        let object = f.param(0);
        let next = f.temp(node.ref_to(true));
        f.ins().global_get(top).local_set(next);
        let nodes = f.loop_(BlockType::Empty);
        f.ins().local_get(next).ref_is_null();
        f.if_(BlockType::Empty);
        f.ins().i32_const(0).return_();
        f.end();
        f.ins()
            .local_get(next)
            .ref_as_non_null()
            .struct_get(node, 0)
            .local_get(object)
            .ref_eq();
        f.if_(BlockType::Empty);
        f.ins().i32_const(1).return_();
        f.end();
        f.ins()
            .local_get(next)
            .ref_as_non_null()
            .struct_get(node, 1)
            .local_set(next);
        f.br(nodes);
        f.end();
        f.ins().unreachable();
        m.add_func(ty, f.finish())
    }

    /// Pops an object and puts it on the top of the stack of the objects
    /// whose `repr` runs, and opens the `str` that runs with it there,
    /// which [`Self::end_during_repr`] closes. The value comes next.
    pub fn begin_during_repr(&self, f: &mut FuncState) -> Label {
        self.push_repr(f);
        self.exc
            .open_guard(f, BlockType::Result(self.str.val_type(false)))
    }

    /// Closes the value that [`Self::begin_during_repr`] opened, and takes
    /// the object off the stack after the value and on the way of an
    /// exception of the value, as the `finally` of CPython does. The
    /// exception goes on with the site that raised it.
    pub fn end_during_repr(&self, f: &mut FuncState, done: Label) {
        close_guard(f, done);
        self.pop_repr(f);
        self.exc.reraise(f, None);
        f.end();
        self.pop_repr(f);
    }

    fn push_repr(&self, f: &mut FuncState) {
        let (node, top) = self.repr_stack();
        f.ins().global_get(top).struct_new(node).global_set(top);
    }

    fn pop_repr(&self, f: &mut FuncState) {
        let (node, top) = self.repr_stack();
        f.ins()
            .global_get(top)
            .ref_as_non_null()
            .struct_get(node, 1)
            .global_set(top);
    }

    /// Pushes the member at `member` of `class`.
    pub fn member(&self, f: &mut FuncState, class: ClassId, member: u32) {
        let global = self
            .members
            .get(class.index())
            .and_then(|members| members.get(member as usize))
            .expect("a member of the class");
        f.ins().global_get(*global).ref_as_non_null();
    }

    /// Pops a uniform value and pushes the `bool` of whether it is an
    /// object of `class`, the base of each `IntEnum`.
    pub(super) fn is_int_member(&self, f: &mut FuncState, class: ClassId) {
        f.ins().ref_test(self.class(class).heap_type());
    }
}
