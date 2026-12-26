//! How each value is laid out in wasm. No other module knows it.

mod array;
mod float;
mod int;
pub(super) mod str;
mod uniform;

use std::collections::{BTreeSet, HashMap};

use wasm_encoder::{BlockType, ConstExpr, HeapType, MemArg, MemArgTarget, StorageType, ValType};

use super::dispatch;
use super::layout::Layout;
use super::module::{
    Composite, FuncIdx, FuncState, GlobalIdx, Ins, Label, LocalIdx, ModuleState, TypeIdx,
};
use super::runtime::exc::{Exceptions, Raisable, STRUCT, SystemExit, Try, close_guard};
use super::runtime::host::{Capture, Host};
use crate::cpython::{Class, MATH_DOMAIN_ERROR, MEMORY_ERROR, Message, STR_INDEX_OUT_OF_RANGE};
use crate::ir::{
    ArithOp, ArrayId, ArrayType, BitOp, Capture as CaptureOf, Case, Choice, ClassId, CmpOp,
    CodePointSet, DivOp, FUNCTION_REPR, FloatFunc2, FloatOp, FuncId, FuncType, FuncTypeId,
    Identity, Literal, MathFunc, MathFunc2, Raising, Rep, SiteFrame, UserClass, ValueKind,
};
use array::ArrayRepr;
use float::FloatRepr;
use int::IntRepr;
use str::{StrRepr, Text};
pub(super) use uniform::UNIFORM;
use uniform::UniformRepr;

/// The `hash` of `None`, a constant since CPython 3.12.
const NONE_HASH: i64 = 4238894112;

/// How an optional field without a flag shows that it has no value. The
/// field holds a value that no value of its rep is.
#[derive(Clone, Copy)]
pub(super) enum Absent {
    /// Null, for a rep whose values are never null.
    Null,
    /// An `i32` outside the values of the rep.
    I32(i32),
    /// The object that the global holds, which nothing else holds.
    Sentinel(GlobalIdx),
}

/// Returns `true` if an optional field of `rep` needs a flag beside it,
/// because each value of its type may be a value of the rep, `false`
/// otherwise.
pub(super) fn needs_flag(rep: Rep) -> bool {
    match rep {
        Rep::Float | Rep::I64 | Rep::I32 | Rep::Array(_) | Rep::Func(_) => true,
        Rep::Int
        | Rep::Bool
        | Rep::Str
        | Rep::None
        | Rep::StrOrNone
        | Rep::Uniform
        | Rep::Object(_)
        | Rep::ObjectOrNone(_) => false,
    }
}

pub(crate) struct Reprs {
    int: IntRepr,
    float: FloatRepr,
    str: StrRepr,
    uniform: UniformRepr,
    array: ArrayRepr,
    /// `(func (param (ref null eq)))`, which writes a value of a union. A
    /// module that writes none goes without it.
    write_uniform: Option<FuncIdx>,
    /// `(func (param (ref null eq) (ref null eq)) (result i32))`, which
    /// compares two values of a union, as [`Self::add_compare_uniform`]
    /// says.
    compare_uniform: Option<FuncIdx>,
    /// The function of [`Self::uniform_eq`] for each list of dataclasses
    /// and their functions.
    uniform_eqs: HashMap<Vec<(ClassId, FuncIdx)>, FuncIdx>,
    /// `(func (param (ref null eq)) (result (ref $Str)))`, which gives the
    /// `repr` of a value of a union. A module that gives none goes without
    /// it.
    repr_uniform: Option<FuncIdx>,
    /// `(func (param (ref null eq)) (result (ref $Str)))`, which gives the
    /// `str` of a value of a union.
    str_uniform: Option<FuncIdx>,
    /// `(func (param (ref null eq)) (result i32))`, which gives the truth
    /// of a value of a union, true for an object.
    truth_uniform: Option<FuncIdx>,
    /// `(func (param (ref null eq)) (result i64))`, which gives the `hash`
    /// of `None`, a number or a `str` of a union.
    hash_uniform: Option<FuncIdx>,
    /// `(func (param (ref null $Obj)) (result i32))`, which gives the
    /// identity of an object, by the root of the classes whose objects it
    /// takes, or `None` when it takes every object.
    identities: HashMap<Option<ClassId>, FuncIdx>,
    /// The global of the last identity given, which the functions of
    /// `identities` share.
    identity_last: Option<GlobalIdx>,
    /// `(func (param (ref null eq)) (result i32))`, which tells whether
    /// the `repr` of an object runs.
    in_repr: Option<FuncIdx>,
    /// The struct of the value of each bound method, of either kind, with
    /// the field of the object. The number of the name of the method is in
    /// the next one.
    bound: Vec<(TypeIdx, u32)>,
    /// `(func (param (ref null eq)) (result i32))`, which tells whether a
    /// value is a bound method.
    is_bound: Option<FuncIdx>,
    /// The ones of [`Self::bound`] of a [`ValueKind::BuiltinMethod`].
    builtin_methods: Vec<(TypeIdx, u32)>,
    /// [`Self::is_bound`] for [`Self::builtin_methods`].
    is_builtin_method: Option<FuncIdx>,
    /// `(func (param (ref null eq) (ref null eq)) (result i32))`, which
    /// tells whether two functions are equal, as [`Self::add_func_eq`]
    /// says.
    func_eq: Option<FuncIdx>,
    /// `(func (param (ref null eq)) (result (ref null eq)))`, which gives
    /// the function that a chain of adapters calls, as
    /// [`Self::add_unwrap`] says.
    unwrap: Option<FuncIdx>,
    /// The struct of each adapter, with the field of the function that it
    /// calls.
    adapters: Vec<(TypeIdx, u32)>,
    exc: Exceptions,
    layout: Layout,
    /// The type of each place of the struct of each class after the id,
    /// with how the place of an optional field without a flag shows that
    /// the field has no value.
    empty_fields: Vec<Vec<(ValType, Option<Absent>)>>,
    /// The global of each member of each class, which `_start` fills.
    members: Vec<Vec<GlobalIdx>>,
    /// The function that gives the `str` of an object of each class, when
    /// the program writes one.
    class_strs: Vec<Option<FuncIdx>>,
    /// The function that gives the `repr` of an object of each class, and
    /// the one that gives the `repr` of a `str`, when the program gives the
    /// `repr` of a value of a union.
    class_reprs: Vec<Option<FuncIdx>>,
    str_repr: Option<FuncIdx>,
    /// As [`Program::func_repr`](crate::ir::Program::func_repr).
    func_repr: Option<FuncIdx>,
    /// The `__eq__` of each copy of a generic class of the prelude, which
    /// takes the object and a uniform value.
    copy_eqs: Vec<(ClassId, FuncIdx)>,
    /// The function that tells whether a tuple of each class of a tuple is
    /// equal to a uniform value.
    tuple_eqs: Vec<(ClassId, FuncIdx)>,
    /// The rep of the items of each type of array.
    array_items: Vec<Rep>,
    /// The struct of a node of the stack of the objects whose `repr` runs,
    /// with the object and the node under it, and the global of the top of
    /// the stack, when a class guards its `repr`.
    repr_stack: Option<(TypeIdx, GlobalIdx)>,
    /// The rep of each cell, in the order of their structs.
    cells: Vec<Rep>,
    /// The base of each `IntEnum`, whose objects are `int`s of the uniform
    /// value.
    int_member: Option<ClassId>,
    /// Whether the value of a function has a field for its identity.
    func_identity: bool,
    /// The type without defaults of each type of function.
    func_roots: Vec<usize>,
    /// The type of the field of each default of each type of function,
    /// from the last parameter to the first.
    func_defaults: Vec<Vec<ValType>>,
}

/// The types of the program that the module lays out.
#[derive(Clone, Copy)]
pub(crate) struct Types<'p> {
    pub classes: &'p [UserClass],
    pub arrays: &'p [ArrayType],
    pub funcs: &'p [FuncType],
    /// The type of function, the captures and the kind of each function
    /// that captures variables.
    pub closures: &'p [(FuncTypeId, &'p [CaptureOf], ValueKind)],
    /// The rep of each cell.
    pub cells: &'p [Rep],
    /// The base of each `IntEnum`.
    pub int_member: Option<ClassId>,
    /// The objects that have a field for their identity.
    pub identity: &'p Identity,
    /// Whether the value of a function has a field for its identity.
    pub func_identity: bool,
    /// `Raisable`, the root of every exception.
    pub raisable: ClassId,
    /// Whether the program sets the cause of an exception.
    pub chained: bool,
}

/// The field `value` of a member of an `IntEnum`, after `name`.
const INT_MEMBER_VALUE: u32 = 1;

impl Reprs {
    /// The representations of a module with the types of `types`, which
    /// runs doctests when `tests` is `true`.
    pub fn new(m: &mut ModuleState, host: &Host, tests: bool, types: &Types) -> Self {
        let Types {
            classes,
            arrays,
            funcs,
            closures,
            cells,
            int_member,
            identity,
            func_identity,
            raisable,
            chained,
        } = *types;
        let own = (classes
            .iter()
            .flat_map(|class| class.members.iter().flatten()))
        .any(|field| matches!(field, Literal::Own(_)));
        let mut str = StrRepr::ucs4(m, host, own);
        let exc = Exceptions::new(m, host, &mut str, tests);
        let int = IntRepr::i31(m, &mut str, &exc);
        let float = FloatRepr::f64(host);
        // A field of a class may hold an object of any class, its own too,
        // or an array, and an item of an array may be an object, so the
        // types refer to each other by the indices that they will have in
        // their rec group.
        let layout = Layout::new(
            m.next_type_index(),
            classes,
            (arrays.len(), funcs.len(), closures.len(), cells.len()),
            identity,
            (raisable, exc.frame(), chained),
        );
        let array_types: Vec<TypeIdx> = (0..arrays.len()).map(|i| layout.array(i)).collect();
        let mut reprs = Reprs {
            int,
            float,
            str,
            uniform: UniformRepr::new(),
            array: ArrayRepr::new(m, &array_types),
            write_uniform: None,
            repr_uniform: None,
            str_uniform: None,
            truth_uniform: None,
            hash_uniform: None,
            identities: HashMap::new(),
            identity_last: None,
            compare_uniform: None,
            uniform_eqs: HashMap::new(),
            in_repr: None,
            bound: Vec::new(),
            is_bound: None,
            builtin_methods: Vec::new(),
            is_builtin_method: None,
            func_eq: None,
            unwrap: None,
            adapters: Vec::new(),
            exc,
            layout,
            members: Vec::new(),
            class_strs: Vec::new(),
            class_reprs: Vec::new(),
            empty_fields: Vec::new(),
            str_repr: None,
            func_repr: None,
            copy_eqs: Vec::new(),
            tuple_eqs: Vec::new(),
            array_items: arrays.iter().map(|array| array.item).collect(),
            repr_stack: None,
            cells: cells.to_vec(),
            int_member,
            func_identity,
            func_roots: Vec::new(),
            func_defaults: Vec::new(),
        };
        let field_type = |class: &UserClass, rep| {
            let ty = if class.unset {
                reprs.local_type(rep)
            } else {
                reprs.value_type(rep)
            };
            ty.expect("a field has a value")
        };
        // A flag is an `i32`, 1 when its field has a value.
        let empty_fields: Vec<Vec<(ValType, Option<Absent>)>> = (classes.iter().zip(0..))
            .map(|(class, i)| {
                let id = ClassId::new(i);
                (class.fields.iter().zip(0..))
                    .flat_map(|(&rep, field)| {
                        let value = reprs.layout.slot(id, field).map(|_| field_type(class, rep));
                        let flag = reprs.layout.flag(id, field).map(|_| ValType::I32);
                        value.into_iter().chain(flag).map(|ty| (ty, None))
                    })
                    .collect()
            })
            .collect();
        let structs: Vec<Composite> = (classes.iter().zip(&empty_fields).zip(0..))
            .map(|((class, fields), i)| {
                let types: Vec<ValType> = fields.iter().map(|(ty, _)| *ty).collect();
                reprs
                    .layout
                    .class_struct(ClassId::new(i), &types, class.mutable)
            })
            .collect();
        reprs.empty_fields = empty_fields;
        let of_kind = |kind| {
            (closures.iter().enumerate())
                .filter(move |(_, (_, _, other))| *other == kind)
                .map(|(i, (ty, _, _))| (i, *ty))
        };
        let root = reprs.layout.root();
        let mut composites = Vec::new();
        for &class in reprs.layout.order() {
            let base = match reprs.layout.base(class) {
                Some(base) => reprs.layout.class(base),
                None => root,
            };
            composites.push((class.index(), base, !reprs.layout.is_open(class)));
        }
        for i in 0..classes.len() {
            let class = ClassId::new(i);
            if reprs.layout.is_open(class) {
                composites.push((i, reprs.layout.class(class), true));
            }
        }
        let root_struct = reprs.layout.root_struct();
        let mut composites: Vec<(&Composite, Option<TypeIdx>, bool)> =
            std::iter::once((&root_struct, None, false))
                .chain(composites.into_iter().map(|(i, base, is_final)| {
                    (structs.get(i).expect("a class"), Some(base), is_final)
                }))
                .collect();
        let mut others = Vec::new();
        for array in arrays {
            let item = reprs.local_type(array.item).expect("an item has a value");
            others.push((ArrayRepr::composite(item), None, true));
        }
        let ids: HashMap<(&[Rep], Rep, usize), usize> = (funcs.iter().enumerate())
            .map(|(i, func)| ((&func.params[..], func.ret, func.defaults), i))
            .collect();
        let with_defaults = |func: &FuncType, defaults: usize| {
            *ids.get(&(&func.params[..], func.ret, defaults))
                .expect("a type of function with fewer defaults")
        };
        // The code of a value of a type with defaults has the type of the
        // code of the type without them.
        reprs.func_roots = (funcs.iter()).map(|func| with_defaults(func, 0)).collect();
        reprs.func_defaults = (funcs.iter())
            .map(|func| {
                let first = func.params.len() - func.defaults;
                (func.params.get(first..).unwrap_or_default().iter().rev())
                    .map(|rep| reprs.local_type(*rep).expect("a parameter has a value"))
                    .collect()
            })
            .collect();
        // The captures follow the code and the defaults.
        let structs_of = |kind| -> Vec<(TypeIdx, u32)> {
            (of_kind(kind))
                .map(|(i, ty)| (reprs.layout.closure(i), reprs.first_capture(ty)))
                .collect()
        };
        let adapters = structs_of(ValueKind::Adapter);
        let builtin_methods = structs_of(ValueKind::BuiltinMethod);
        let mut bound = structs_of(ValueKind::Bound);
        bound.extend(&builtin_methods);
        reprs.adapters = adapters;
        reprs.builtin_methods = builtin_methods;
        reprs.bound = bound;
        // The struct of a value of a type of function is open, for the
        // values whose code captures variables and for the values of the
        // type with one more default, which add its field.
        for (i, func) in funcs.iter().enumerate() {
            let (value, _) = reprs.layout.func(i);
            let params = std::iter::once(value.ref_to(true))
                .chain(
                    func.params
                        .iter()
                        .map(|rep| reprs.local_type(*rep).expect("a parameter has a value")),
                )
                .collect();
            let results = reprs.value_type(func.ret).into_iter().collect();
            let fields = reprs.value_fields(FuncTypeId::new(i));
            let base = (func.defaults.checked_sub(1))
                .map(|fewer| reprs.layout.func(with_defaults(func, fewer)).0);
            others.push((Composite::Struct(fields), base, false));
            others.push((Composite::Func(params, results), None, true));
        }
        for (ty, captures, _) in closures {
            let (value, _) = reprs.layout.func(ty.index());
            let fields = (reprs.value_fields(*ty).into_iter())
                .chain(captures.iter().map(|capture| {
                    let ty = if capture.cell {
                        reprs.cell_type(capture.rep).ref_to(true)
                    } else {
                        reprs
                            .local_type(capture.rep)
                            .expect("a capture has a value")
                    };
                    (StorageType::Val(ty), false)
                }))
                .collect();
            others.push((Composite::Struct(fields), Some(value), true));
        }
        // A cell holds its value and whether the variable has one.
        for rep in cells {
            let value = reprs.local_type(*rep).expect("a cell has a value");
            others.push((
                Composite::Struct(vec![
                    (StorageType::Val(value), true),
                    (StorageType::Val(ValType::I32), true),
                ]),
                None,
                true,
            ));
        }
        let node = reprs.layout.repr_node();
        let guarded = classes.iter().any(|class| class.repr_guard);
        if guarded {
            let object = UNIFORM;
            others.push((
                Composite::Struct(vec![
                    (StorageType::Val(object), false),
                    (StorageType::Val(node.ref_to(true)), false),
                ]),
                None,
                true,
            ));
        }
        composites.extend(
            others
                .iter()
                .map(|(composite, base, is_final)| (composite, *base, *is_final)),
        );
        let mut group = m.rec_group(&composites);
        if guarded {
            let top = m.global(node.ref_to(true), &ConstExpr::ref_null(node.heap_type()));
            reprs.repr_stack = Some((group.pop().expect("the node of the stack"), top));
        }
        let mut group_arrays = group.split_off(reprs.layout.class_types());
        group_arrays.truncate(array_types.len());
        debug_assert_eq!(group_arrays, array_types, "the arrays in their rec group");
        group.truncate(1 + classes.len());
        debug_assert_eq!(
            group.first(),
            Some(&root),
            "the root first in its rec group"
        );
        debug_assert_eq!(
            group.get(1..).expect("the classes after the root"),
            reprs
                .layout
                .order()
                .iter()
                .map(|class| reprs.layout.class(*class))
                .collect::<Vec<_>>(),
            "the classes in their rec group"
        );
        reprs.members = classes
            .iter()
            .enumerate()
            .map(|(i, class)| {
                let class_id = ClassId::new(i);
                class
                    .members
                    .iter()
                    .map(|fields| reprs.member_global(m, class_id, fields))
                    .collect()
            })
            .collect();
        reprs.mark_absent(m, classes);
        reprs
    }

    /// Gives the place of each optional field without a flag how it shows
    /// that the field has no value.
    fn mark_absent(&mut self, m: &mut ModuleState, classes: &[UserClass]) {
        let mut sentinels = HashMap::new();
        for (class, i) in classes.iter().zip(0..) {
            let id = ClassId::new(i);
            let optional = (class.fields.iter().zip(&class.optional).zip(0..))
                .filter(|((_, optional), _)| **optional);
            for ((&rep, _), field) in optional {
                if self.layout.flag(id, field).is_some() {
                    continue;
                }
                let absent = match rep {
                    Rep::Str => Absent::Null,
                    Rep::Int => self.int.absent(),
                    // `False` and `True` are 0 and 1.
                    Rep::Bool => Absent::I32(2),
                    // A null object stands for a `None` that a field got
                    // after the test that narrows it.
                    Rep::StrOrNone | Rep::Uniform | Rep::Object(_) | Rep::ObjectOrNone(_) => {
                        let ty = self.local_type(rep).expect("a field has a value");
                        Absent::Sentinel(
                            *sentinels.entry(ty).or_insert_with(|| self.sentinel(m, rep)),
                        )
                    }
                    Rep::None | Rep::Float | Rep::I64 | Rep::I32 | Rep::Array(_) | Rep::Func(_) => {
                        unreachable!("a field of {rep:?} without a flag")
                    }
                };
                let slot = self.layout.slot(id, field).expect("a field with a value");
                self.place_mut(id, slot).1 = Some(absent);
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
            Rep::Uniform => {
                self.header(&mut ins, None);
                ins.struct_new(self.layout.root());
            }
            Rep::Object(class) | Rep::ObjectOrNone(class) => {
                self.header(&mut ins, Some(class));
                for (ty, _) in self.empty_fields.get(class.index()).expect("a class") {
                    zero(&mut ins, *ty, str);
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
    fn member_global(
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
            Literal::Boxed(literal) => self.uniform.prepare_box(m, literal.rep()),
            Literal::Unset(Rep::Str) => texts.push(self.str.literal_text(m, "")),
            Literal::Int(_)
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
            Literal::Int(value) => self.int.init_literal(ins, *value),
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
            Literal::Boxed(literal) => match **literal {
                Literal::Int(value) => {
                    self.int.init_literal(ins, value);
                    self.uniform.box_int(ins);
                }
                Literal::Float(value) => {
                    ins.f64_const(value.into());
                    self.uniform.box_prepared_float(ins);
                }
                Literal::Bool(value) => {
                    ins.global_get(self.uniform.bool_global(value));
                }
                _ => unreachable!("a boxed literal of an int, a float or a bool"),
            },
            Literal::Unset(rep) => match rep {
                Rep::Int => self.int.init_literal(ins, 0),
                Rep::Float => {
                    ins.f64_const(0.0.into());
                }
                Rep::Bool => {
                    ins.i32_const(0);
                }
                Rep::Str => {
                    let text = texts.next().expect("the text");
                    self.str.push_text(ins, text);
                }
                Rep::Uniform => {
                    ins.ref_null(uniform::EQ);
                }
                _ => unreachable!("an unset field of {rep:?} in a member"),
            },
        }
    }

    /// Takes the function that gives the `str` of an object of each class,
    /// for the classes whose objects the program writes.
    pub fn set_class_strs(&mut self, strs: Vec<Option<FuncIdx>>) {
        self.class_strs = strs;
    }

    /// Takes the function that gives the `repr` of an object of each class,
    /// and the one that gives the `repr` of a `str`, for a program that
    /// gives the `repr` of a value of a union, and the one for a function
    /// of the builtins.
    pub fn set_reprs(
        &mut self,
        classes: Vec<Option<FuncIdx>>,
        str: Option<FuncIdx>,
        func: Option<FuncIdx>,
    ) {
        self.func_repr = func;
        self.class_reprs = classes;
        self.str_repr = str;
    }

    /// Takes the `__eq__` of each copy of a generic class of the prelude
    /// whose objects the program makes.
    pub fn set_copy_eqs(&mut self, eqs: Vec<(ClassId, FuncIdx)>) {
        self.copy_eqs = eqs;
    }

    /// Sets the function that tells whether a tuple of each class of a
    /// tuple is equal to a uniform value.
    pub fn set_tuple_eqs(&mut self, eqs: Vec<(ClassId, FuncIdx)>) {
        self.tuple_eqs = eqs;
    }

    /// Pops a value of a union and pushes its `repr`, which may raise.
    pub fn uniform_repr(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        let func = match self.repr_uniform {
            Some(func) => func,
            None => {
                let func = self.add_repr_uniform(m);
                self.repr_uniform = Some(func);
                func
            }
        };
        f.ins().call(func);
    }

    /// Pops a value of a union and pushes its `str`, which may raise.
    pub fn uniform_str(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        let func = match self.str_uniform {
            Some(func) => func,
            None => {
                let func = self.add_str_uniform(m);
                self.str_uniform = Some(func);
                func
            }
        };
        f.ins().call(func);
    }

    /// Defines the function that gives the `str` of a value of a union,
    /// after the test of its type.
    fn add_str_uniform(&mut self, m: &mut ModuleState) -> FuncIdx {
        let results = [self.str.val_type(false)];
        let classes = self.str_classes();
        self.add_uniform_dispatch(m, &results, classes, |reprs, m, f, rep| match rep {
            Rep::None => reprs.str.literal(m, f, "None"),
            // The `str` of a member of a `StrEnum` is not the member.
            Rep::Str => reprs.str.plain(m, f),
            Rep::Object(class) => {
                f.ins().call(reprs.class_str(class));
            }
            rep => reprs.str_of(m, f, rep),
        })
    }

    /// Defines the function that gives the `repr` of a value of a union,
    /// after the test of its type.
    fn add_repr_uniform(&mut self, m: &mut ModuleState) -> FuncIdx {
        let results = [self.str.val_type(false)];
        let classes = (0..self.layout.classes()).map(ClassId::new).collect();
        self.add_uniform_dispatch(m, &results, classes, |reprs, m, f, rep| match rep {
            Rep::None => reprs.str.literal(m, f, "None"),
            Rep::Str => {
                f.ins().call(reprs.str_repr.expect("the repr of a str"));
            }
            Rep::Object(class) => match reprs.class_reprs.get(class.index()).copied().flatten() {
                Some(repr) => {
                    f.ins().call(repr);
                }
                // The `repr` of the object needs the `repr` of a function.
                None => {
                    reprs.str.literal(m, f, FUNCTION_REPR);
                    reprs.raise_text(m, f, Class::Limit);
                }
            },
            rep => reprs.str_of(m, f, rep),
        })
    }

    /// Defines a function that takes a value of a union, tests its type,
    /// and runs `on` with the rep of its value, which `on` finds on the
    /// stack in the form of that rep. `None` has no value on the stack. A
    /// value of a class out of `classes` stops the program. The function
    /// gives a `str`, or writes it when `results` is empty.
    fn add_uniform_dispatch(
        &mut self,
        m: &mut ModuleState,
        results: &[ValType],
        classes: Vec<ClassId>,
        on: fn(&mut Self, &mut ModuleState, &mut FuncState, Rep),
    ) -> FuncIdx {
        let ty = m.func_type(&[UNIFORM], results);
        let mut f = FuncState::new(1);
        let value = f.param(0);
        f.ins().local_get(value).ref_is_null();
        f.if_(BlockType::Empty);
        on(self, m, &mut f, Rep::None);
        f.ins().return_();
        f.end();
        let str = self.str.type_index().heap_type();
        let tests: Vec<(Rep, HeapType)> = self
            .uniform
            .boxes(m)
            .into_iter()
            .chain([(Rep::Str, str)])
            .collect();
        for (rep, ty) in tests {
            f.ins().local_get(value).ref_test(ty);
            f.if_(BlockType::Empty);
            f.ins().local_get(value);
            self.narrow(m, &mut f, Rep::Uniform, rep);
            on(self, m, &mut f, rep);
            f.ins().return_();
            f.end();
        }
        // The class `str` as a function is an adapter that holds the class.
        if !self.adapters.is_empty() {
            f.ins().local_get(value);
            self.unwrap(m, &mut f);
            f.ins().local_set(value);
        }
        // The arm of the exact class of an object, so an object of a
        // subclass goes to its own class.
        f.ins().local_get(value);
        dispatch::class_id(&mut f, &self.layout, Rep::Uniform, false);
        let ids = self.layout.ids_of(classes.iter().copied());
        dispatch::by_id(&mut f, &ids, false, &mut |f, i| {
            let class = *classes.get(i).expect("a class of an arm");
            f.ins().local_get(value);
            dispatch::as_exact(f, &self.layout, class);
            on(self, m, f, Rep::Object(class));
            f.ins().return_();
        });
        // A function of the builtins has a `repr` without an address.
        if let Some(repr) = self.func_repr {
            let found = f.local(self.str.val_type(true));
            f.ins().local_get(value).call(repr).local_tee(found);
            f.ins().ref_is_null().i32_eqz();
            f.if_(BlockType::Empty);
            f.ins().local_get(found).ref_as_non_null();
            if results.is_empty() {
                self.str.write(&mut f);
            }
            f.ins().return_();
            f.end();
        }
        // CPython writes another function with its address, which spython
        // does not give it.
        for i in 0..self.layout.funcs() {
            f.ins()
                .local_get(value)
                .ref_test(self.func_value(FuncTypeId::new(i)).heap_type());
            f.if_(BlockType::Empty);
            self.str.literal(m, &mut f, FUNCTION_REPR);
            self.raise_text(m, &mut f, Class::Limit);
            f.end();
        }
        f.ins().unreachable();
        m.add_func(ty, f.finish())
    }

    /// Pops an object of `class` and pushes its field at `field`. A field
    /// has the type of a value of its rep, and a field of `None` pushes
    /// nothing.
    pub fn field(&self, f: &mut FuncState, class: ClassId, field: u32, rep: Rep) {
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
                let func = self.add_identity(m, object, Layout::IDENTITY);
                self.identities.insert(root, func);
                func
            }
        };
        f.ins().call(func);
    }

    /// The function that gives the identity in `field` of a value of the
    /// struct `ty`, an object or a function. The global holds the last number given, which every such
    /// function shares, and the check of an `int` stops the program at a
    /// number outside 31 bits, which would not fit in the result.
    fn add_identity(&mut self, m: &mut ModuleState, object: TypeIdx, field: u32) -> FuncIdx {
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
        f.ins().local_get(number).return_();
        f.end();
        f.ins()
            .global_get(last)
            .i64_extend_i32_u()
            .i64_const(1)
            .i64_add();
        self.int.i64_as_int(&mut f);
        f.ins()
            .local_tee(number)
            .global_set(last)
            .local_get(value)
            .local_get(number)
            .struct_set(object, field)
            .local_get(number);
        m.add_func(ty, f.finish())
    }

    /// Pushes the fields before the fields of the class of a new object of
    /// `class`, or of the root with the id -1 when `class` is `None`. The
    /// object has no identity until the program asks for it.
    fn header(&self, ins: &mut Ins, class: Option<ClassId>) {
        ins.i32_const(class.map_or(-1, |class| self.layout.id(class)));
        if self.layout.has_identity(class) {
            ins.i32_const(0);
        }
        if self.layout.has_traceback(class) {
            ins.ref_null(self.layout.frame().heap_type())
                .ref_null(STRUCT)
                .ref_null(uniform::EQ);
            if self.layout.is_chained() {
                ins.ref_null(STRUCT).i32_const(0);
            }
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
        let fields = self.empty_fields.get(class.index()).expect("a class");
        for place in fields {
            self.push_absent(f, *place);
        }
        f.ins().struct_new(self.layout.exact(class));
    }

    /// Pushes the value of a place of `ty` that has no value, as `absent`
    /// shows, or the null or the zero of `ty` without `absent`.
    fn push_absent(&self, f: &mut FuncState, (ty, absent): (ValType, Option<Absent>)) {
        match absent {
            Some(Absent::I32(value)) => {
                f.ins().i32_const(value);
            }
            Some(Absent::Sentinel(sentinel)) => {
                f.ins().global_get(sentinel);
            }
            Some(Absent::Null) | None => zero(&mut f.ins(), ty, self.str.type_index()),
        }
    }

    /// The types of the classes of the program.
    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// Pops an object of `class` and a value of the field at `field`, and
    /// sets the field to the value, and its flag when it has one.
    pub fn set_field(&self, f: &mut FuncState, class: ClassId, field: u32) {
        let slot = self
            .layout
            .slot(class, field)
            .expect("an assigned field has a value");
        let ty = self.class(class);
        let Some(flag) = self.layout.flag(class, field) else {
            f.ins().struct_set(ty, slot);
            return;
        };
        let (value_type, _) = *self.place(class, slot);
        let value = f.temp(value_type);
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
    pub fn clear_field(&self, f: &mut FuncState, class: ClassId, field: u32) {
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
    pub fn has_value(&self, f: &mut FuncState, class: ClassId, field: u32) {
        let ty = self.class(class);
        if let Some(flag) = self.layout.flag(class, field) {
            f.ins().struct_get(ty, flag);
            return;
        }
        let slot = self
            .layout
            .slot(class, field)
            .expect("an optional field without a flag has a value");
        let absent = self.place(class, slot).1.expect("an optional field");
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

    /// The type of the place `slot` of the struct of `class`, which counts
    /// the fields of the root, and how the place shows that its field has
    /// no value.
    fn place(&self, class: ClassId, slot: u32) -> &(ValType, Option<Absent>) {
        let place = (slot - self.layout.header(class)) as usize;
        (self.empty_fields.get(class.index()))
            .and_then(|fields| fields.get(place))
            .expect("a place of the struct")
    }

    /// [`Self::place`], to change.
    fn place_mut(&mut self, class: ClassId, slot: u32) -> &mut (ValType, Option<Absent>) {
        let place = (slot - self.layout.header(class)) as usize;
        (self.empty_fields.get_mut(class.index()))
            .and_then(|fields| fields.get_mut(place))
            .expect("a place of the struct")
    }

    /// The node and the top of the stack of the objects whose `repr` runs.
    fn repr_stack(&self) -> (TypeIdx, GlobalIdx) {
        self.repr_stack.expect("a class that guards its repr")
    }

    /// Pops an object and pushes whether its `repr` runs, as an `i32`.
    pub fn in_repr(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        let func = match self.in_repr {
            Some(func) => func,
            None => {
                let func = self.add_in_repr(m);
                self.in_repr = Some(func);
                func
            }
        };
        f.ins().call(func);
    }

    /// Defines the function that looks for its object in the stack of the
    /// objects whose `repr` runs.
    fn add_in_repr(&self, m: &mut ModuleState) -> FuncIdx {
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

    /// Opens the code of the module or of a function, where the handler
    /// that `end_module` or `end_function` adds catches an exception.
    pub fn begin(&self, f: &mut FuncState) {
        self.exc.begin(f);
    }

    /// Closes what [`Self::begin`] opened in the module, where an exception
    /// that nothing catches writes the traceback and ends the program.
    /// `site` is the local that holds the site of the instruction that may
    /// raise.
    pub fn end_module(&self, f: &mut FuncState, site: LocalIdx) {
        self.exc.end_module(f, site);
    }

    /// Pushes 1 when a call has room for one more frame, and 0 when the call
    /// raises `RecursionError`.
    pub fn call_fits(&self, f: &mut FuncState) {
        self.exc.call_fits(f);
    }

    /// Counts the frame of the function that starts.
    pub fn enter(&self, f: &mut FuncState) {
        self.exc.enter(f);
    }

    /// Adds `delta` to the number of the frames.
    pub fn add_depth(&self, f: &mut FuncState, delta: i32) {
        self.exc.add_depth(f, delta);
    }

    /// Drops the frame of the function that returns.
    pub fn leave(&self, f: &mut FuncState) {
        self.exc.leave(f);
    }

    /// Closes what [`Self::begin`] opened in a function, where an exception
    /// goes on to the caller with the frame of the function.
    pub fn end_function(&self, f: &mut FuncState, site: LocalIdx) {
        self.exc.end_function(f, site);
    }

    /// Opens a `try`, whose body comes next.
    pub fn begin_try(&self, f: &mut FuncState) -> Try {
        self.exc.begin_try(f)
    }

    /// Closes the body of a `try`. The `else` comes next, and then
    /// [`Self::catch`].
    pub fn end_try_body(&self, f: &mut FuncState) {
        self.exc.end_try_body(f);
    }

    /// Closes the `else` of a `try`, and keeps the exception of the body
    /// in `caught`, with the frame of the site when `site` holds one. The
    /// handler comes next.
    pub fn catch(&self, f: &mut FuncState, open: &Try, caught: LocalIdx, site: Option<LocalIdx>) {
        self.exc.catch(f, open, caught, site);
    }

    /// Pops an exception and a site, and adds the frame of the site to the
    /// traceback of the exception.
    pub fn add_frame(&self, f: &mut FuncState) {
        self.exc.add_frame(f);
    }

    /// Pops an exception whose traceback has the frame of the code, and
    /// raises it again, without a new frame. `site` is the local that holds
    /// the site of the code, if the code has a frame.
    pub fn reraise(&self, f: &mut FuncState, site: Option<LocalIdx>) {
        self.exc.reraise(f, site);
    }

    /// Adds what the module needs once the program is emitted, with the
    /// text of the frame of each site. Returns the function that builds the
    /// `str` literals, which `_start` calls before any other code.
    pub fn finish(&mut self, m: &mut ModuleState, sites: &[SiteFrame]) -> Option<FuncIdx> {
        self.exc.finish(m, &self.str, sites);
        self.str.literals(m)
    }

    /// The type of a local that holds a value of `rep`, and `None` for a
    /// rep that has no value. A reference is nullable in a local, and
    /// [`Self::load`] reads it back.
    pub fn local_type(&self, rep: Rep) -> Option<ValType> {
        match rep {
            Rep::Int => Some(self.int.val_type()),
            Rep::Float => Some(self.float.val_type()),
            // `False` and `True` are the `i32` 0 and 1.
            Rep::Bool => Some(ValType::I32),
            Rep::Str | Rep::StrOrNone => Some(self.str.val_type(true)),
            Rep::Uniform => Some(UNIFORM),
            Rep::Object(class) | Rep::ObjectOrNone(class) => Some(self.class(class).ref_to(true)),
            Rep::Array(array) => Some(self.array_type(array).ref_to(true)),
            Rep::I64 => Some(ValType::I64),
            Rep::I32 => Some(ValType::I32),
            Rep::Func(ty) => Some(self.func_value(ty).ref_to(true)),
            Rep::None => None,
        }
    }

    /// The struct of a cell of `rep`.
    pub fn cell_type(&self, rep: Rep) -> TypeIdx {
        let cell = self
            .cells
            .iter()
            .position(|other| *other == rep)
            .expect("a rep of a cell");
        self.layout.cell(cell)
    }

    /// The struct of a value of the function at `closure` among the
    /// functions that capture variables.
    pub fn closure_type(&self, closure: usize) -> TypeIdx {
        self.layout.closure(closure)
    }

    /// Pushes a value of `rep` from a field or a local that may hold null
    /// for a value that is never null.
    pub fn non_null(&self, f: &mut FuncState, rep: Rep) {
        non_null(f, rep);
    }

    /// The struct of a value of the type of function `ty`.
    pub fn func_value(&self, ty: FuncTypeId) -> TypeIdx {
        self.layout.func(ty.index()).0
    }

    /// The type of the code of a value of the type of function `ty`, the
    /// code of the type without defaults.
    pub fn func_code(&self, ty: FuncTypeId) -> TypeIdx {
        let root = *self.func_roots.get(ty.index()).expect("a type of function");
        self.layout.func(root).1
    }

    /// The field of the first capture of a value of the type of function
    /// `ty`, after the defaults.
    pub fn first_capture(&self, ty: FuncTypeId) -> u32 {
        let defaults = self
            .func_defaults
            .get(ty.index())
            .expect("a type of function");
        self.first_default() + u32::try_from(defaults.len()).expect("few defaults")
    }

    /// The field of the first default of a value of a type of function,
    /// after the code and the identity.
    pub fn first_default(&self) -> u32 {
        Self::FUNC_IDENTITY + u32::from(self.func_identity)
    }

    /// The field of the identity of a function, 0 until its `hash` asks for
    /// it.
    const FUNC_IDENTITY: u32 = 1;

    /// Whether the value of a function has the field of its identity.
    pub fn func_identity(&self) -> bool {
        self.func_identity
    }

    /// The fields of the struct of a value of the type of function `ty`,
    /// the code, the identity and then the defaults.
    fn value_fields(&self, ty: FuncTypeId) -> Vec<(StorageType, bool)> {
        let code = self.func_code(ty);
        let defaults = self
            .func_defaults
            .get(ty.index())
            .expect("a type of function");
        let identity = (StorageType::Val(ValType::I32), true);
        std::iter::once((StorageType::Val(code.ref_to(false)), false))
            .chain(self.func_identity.then_some(identity))
            .chain(defaults.iter().map(|ty| (StorageType::Val(*ty), false)))
            .collect()
    }

    /// The wasm type of an array of the type `array`.
    fn array_type(&self, array: ArrayId) -> TypeIdx {
        self.array.array_type(array.index())
    }

    /// The struct of an object of `class`.
    fn class(&self, class: ClassId) -> TypeIdx {
        self.layout.class(class)
    }

    /// Pushes the `bool` of whether the uniform value in `value` is a value
    /// of `rep`, whose box or array has the type `ty`.
    fn test_uniform(
        &mut self,
        m: &mut ModuleState,
        f: &mut FuncState,
        value: LocalIdx,
        rep: Rep,
        ty: HeapType,
    ) {
        match rep {
            Rep::Int | Rep::Float | Rep::Bool => self.test_box(m, f, value, rep),
            _ => {
                f.ins().local_get(value).ref_test(ty);
            }
        }
    }

    /// Pops a uniform value and pushes the `bool` of whether it is an
    /// object of `class`, the base of each `IntEnum`.
    fn is_int_member(&self, f: &mut FuncState, class: ClassId) {
        f.ins().ref_test(self.class(class).heap_type());
    }

    /// The type of an `int` on the stack.
    fn int_type(&self) -> ValType {
        self.value_type(Rep::Int).expect("an int has a value")
    }

    /// Pushes the `bool` of whether the uniform value in `value` is a value
    /// of `rep`, an `int`, a `float` or a `bool`. A member of an `IntEnum`
    /// is an `int`, and a `bool` is not.
    fn test_box(&mut self, m: &mut ModuleState, f: &mut FuncState, value: LocalIdx, rep: Rep) {
        let ty = self.uniform.box_type(m, rep);
        f.ins().local_get(value).ref_test(ty);
        if let Some(class) = self.int_member
            && rep == Rep::Int
        {
            f.ins().local_get(value);
            self.is_int_member(f, class);
            f.ins().i32_or();
        }
    }

    /// The type of a value of `rep` on the stack, and `None` for a rep that
    /// has no value. An object may be null, which stands for a `None` that
    /// a field got after the test that narrows it.
    pub fn value_type(&self, rep: Rep) -> Option<ValType> {
        match rep {
            Rep::Str => Some(self.str.val_type(false)),
            _ => self.local_type(rep),
        }
    }

    /// Pushes the value of `rep` that `local` holds.
    pub fn load(&self, f: &mut FuncState, rep: Rep, local: LocalIdx) {
        f.ins().local_get(local);
        non_null(f, rep);
    }

    /// A global that holds a value of `rep`. Until the first `global.set`,
    /// it holds a value that no read sees.
    pub fn global(&self, m: &mut ModuleState, rep: Rep) -> GlobalIdx {
        let ty = self.local_type(rep).expect("a variable has a value");
        let init = match rep {
            Rep::Int => self.int.global_init(),
            Rep::Float => self.float.global_init(),
            Rep::Bool => ConstExpr::i32_const(0),
            Rep::I64 => ConstExpr::i64_const(0),
            Rep::I32 => ConstExpr::i32_const(0),
            Rep::None => unreachable!("a variable of rep None"),
            _ => ConstExpr::ref_null(self.null_type(rep)),
        };
        m.global(ty, &init)
    }

    /// Pushes a value of `rep` that no read sees, which is no value for
    /// `None`, as for any value of `None`.
    pub fn unset(&mut self, m: &mut ModuleState, f: &mut FuncState, rep: Rep) {
        match rep {
            Rep::Str => self.str_literal(m, f, ""),
            Rep::Int => self.int_literal(f, 0),
            Rep::Float => self.float_literal(f, 0.0),
            Rep::None => {}
            Rep::Bool | Rep::I32 => {
                f.ins().i32_const(0);
            }
            Rep::I64 => {
                f.ins().i64_const(0);
            }
            _ => {
                f.ins().ref_null(self.null_type(rep));
            }
        }
    }

    /// The heap type of the null of `rep`, a rep of a reference.
    fn null_type(&self, rep: Rep) -> HeapType {
        match self.local_type(rep) {
            Some(ValType::Ref(ty)) => ty.heap_type,
            _ => unreachable!("a rep without a reference"),
        }
    }

    /// Pushes the value of `rep` that `global` holds.
    pub fn load_global(&self, f: &mut FuncState, rep: Rep, global: GlobalIdx) {
        f.ins().global_get(global);
        non_null(f, rep);
    }

    /// Pops a value of `from` and pushes it as a value of `to`, a rep that
    /// holds the values of `from`.
    pub fn widen(&mut self, m: &mut ModuleState, f: &mut FuncState, from: Rep, to: Rep) {
        match (from, to) {
            (Rep::Int, Rep::Uniform) => {
                self.int.as_i32(f);
                self.uniform.box_int(&mut f.ins());
            }
            (Rep::Float, Rep::Uniform) => self.uniform.box_float(m, f),
            (Rep::Bool, Rep::Uniform) => self.uniform.box_bool(m, f),
            (Rep::None, Rep::Uniform) => self.uniform.none(f),
            // A `$Str` is an `eq`, and null is `None` in both.
            (Rep::Str | Rep::StrOrNone, Rep::Uniform) => {}
            (Rep::Str, Rep::StrOrNone) => {}
            (Rep::None, Rep::StrOrNone) => {
                f.ins().ref_null(self.str.type_index().heap_type());
            }
            // An object and the value of a function are an `eq`, and null
            // is `None`.
            (Rep::Object(_) | Rep::ObjectOrNone(_) | Rep::Func(_), Rep::Uniform) => {}
            // The struct of a class is a subtype of the struct of its base.
            (Rep::Object(a), Rep::Object(b) | Rep::ObjectOrNone(b))
            | (Rep::ObjectOrNone(a), Rep::ObjectOrNone(b))
                if self.layout.descends(a, b) => {}
            (Rep::None, Rep::ObjectOrNone(class)) => {
                f.ins().ref_null(self.class(class).heap_type());
            }
            // The struct of a type of function with more defaults is a
            // subtype of the struct of the type with fewer.
            (Rep::Func(_), Rep::Func(_)) => {}
            _ => unreachable!("a widening of {from:?} to {to:?}"),
        }
    }

    /// Pops a value of `from`, a union, and pushes it as a value of `to`,
    /// one of the types of the union, which the checker knows the value to
    /// have.
    pub fn narrow(&mut self, m: &mut ModuleState, f: &mut FuncState, from: Rep, to: Rep) {
        match (from, to) {
            (Rep::StrOrNone | Rep::Uniform | Rep::ObjectOrNone(_), Rep::None) => {
                f.ins().drop();
            }
            (Rep::StrOrNone, Rep::Str) => {
                f.ins().ref_as_non_null();
            }
            // An object may be null.
            (Rep::ObjectOrNone(a), Rep::Object(b)) if a == b => {}
            (Rep::Object(a) | Rep::ObjectOrNone(a), Rep::Object(b) | Rep::ObjectOrNone(b))
                if self.layout.descends(b, a) =>
            {
                dispatch::cast_class(f, &self.layout, b);
            }
            (Rep::Uniform, Rep::Object(class) | Rep::ObjectOrNone(class)) => {
                dispatch::cast_class(f, &self.layout, class);
            }
            (Rep::Uniform, Rep::Str | Rep::StrOrNone) => {
                f.ins()
                    .ref_cast(self.str.type_index().heap_type(), to == Rep::StrOrNone);
            }
            (Rep::Uniform, Rep::Int) => match self.int_member {
                // An `int` in a box is more common than a member, and a
                // `bool` is the rest.
                Some(class) => {
                    let value = f.temp(UNIFORM);
                    let i31 = self.uniform.box_type(m, Rep::Int);
                    f.ins().local_tee(value).ref_test(i31);
                    f.if_(BlockType::Result(self.int_type()));
                    f.ins().local_get(value);
                    self.uniform.unbox_int(m, f);
                    self.int.small_as_int(f);
                    f.else_();
                    f.ins().local_get(value);
                    self.is_int_member(f, class);
                    f.if_(BlockType::Result(self.int_type()));
                    f.ins().local_get(value);
                    dispatch::cast_class(f, &self.layout, class);
                    self.field(f, class, INT_MEMBER_VALUE, Rep::Int);
                    f.else_();
                    f.ins().local_get(value);
                    self.uniform.unbox_bool(m, f);
                    self.int.small_as_int(f);
                    f.end();
                    f.end();
                    f.free(value);
                }
                None => {
                    self.uniform.unbox_int(m, f);
                    self.int.small_as_int(f);
                }
            },
            (Rep::Uniform, Rep::Float) => self.uniform.unbox_float(m, f),
            (Rep::Uniform, Rep::Bool) => self.uniform.unbox_bool(m, f),
            (Rep::Uniform, Rep::Func(ty)) => {
                f.ins().ref_cast(self.func_value(ty).heap_type(), false);
            }
            _ => unreachable!("a narrowing of {from:?} to {to:?}"),
        }
    }

    /// Pops a value of `from`, a union, and pushes the `bool` of whether it
    /// is a value of `to`, one of the types of the union.
    pub fn has(&mut self, m: &mut ModuleState, f: &mut FuncState, from: Rep, to: Rep) {
        let str = self.str.type_index().heap_type();
        match (from, to) {
            (Rep::StrOrNone, Rep::Str) => {
                f.ins().ref_is_null().i32_eqz();
            }
            (Rep::StrOrNone | Rep::Uniform | Rep::ObjectOrNone(_), Rep::None) => {
                f.ins().ref_is_null();
            }
            (Rep::Uniform, Rep::Int | Rep::Float | Rep::Bool) => {
                let value = f.temp(UNIFORM);
                f.ins().local_set(value);
                self.test_box(m, f, value, to);
                f.free(value);
            }
            (Rep::Uniform, Rep::Str) => {
                f.ins().ref_test(str);
            }
            (Rep::Uniform, Rep::StrOrNone) => {
                f.ins().ref_test_nullable(str);
            }
            (Rep::Uniform, Rep::Func(ty)) => {
                f.ins().ref_test(self.func_value(ty).heap_type());
            }
            // Each object of `from` is an object of `to`.
            (Rep::ObjectOrNone(from), Rep::Object(to)) if self.layout.descends(from, to) => {
                f.ins().ref_is_null().i32_eqz();
            }
            (Rep::Uniform | Rep::Object(_) | Rep::ObjectOrNone(_), Rep::Object(class)) => {
                dispatch::test_class(f, &self.layout, class, from, false);
            }
            (Rep::Uniform | Rep::Object(_) | Rep::ObjectOrNone(_), Rep::ObjectOrNone(class)) => {
                dispatch::test_class(f, &self.layout, class, from, true);
            }
            _ => unreachable!("a test of {from:?} for {to:?}"),
        }
    }

    /// Pops a value of `from`, a union, and pushes the `bool` of whether it
    /// is a value of `to`, as `isinstance` finds. A null is no object, and
    /// a `bool` is an `int`.
    pub fn is_instance(&mut self, m: &mut ModuleState, f: &mut FuncState, from: Rep, to: Rep) {
        match (from, to) {
            (Rep::Uniform, Rep::Int) => {
                let bool = self.uniform.box_type(m, Rep::Bool);
                let value = f.temp(UNIFORM);
                f.ins().local_tee(value);
                self.has(m, f, from, to);
                f.ins().local_get(value).ref_test(bool).i32_or();
                f.free(value);
            }
            _ => self.has(m, f, from, to),
        }
    }

    /// Pushes `NotImplemented`, a uniform value.
    pub fn not_implemented(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        self.uniform.not_implemented(m, f);
    }

    /// Pops a value of `rep` and pushes the `bool` of whether it is `None`.
    pub fn is_none(&self, f: &mut FuncState, rep: Rep) {
        match rep {
            Rep::None => {
                f.ins().i32_const(1);
            }
            Rep::StrOrNone | Rep::Uniform | Rep::Object(_) | Rep::ObjectOrNone(_) => {
                f.ins().ref_is_null();
            }
            Rep::Int
            | Rep::Float
            | Rep::Bool
            | Rep::Str
            | Rep::Array(_)
            | Rep::I64
            | Rep::I32
            | Rep::Func(_) => {
                f.ins().drop().i32_const(0);
            }
        }
    }

    /// Pops a function and pushes the `bool` of whether it is a bound
    /// method, or an adapter that calls one.
    pub fn is_bound(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        self.unwrap(m, f);
        let func = match self.is_bound {
            Some(func) => func,
            None => {
                let func = add_is_one_of(m, self.bound.iter().map(|(ty, _)| *ty));
                self.is_bound = Some(func);
                func
            }
        };
        f.ins().call(func);
    }

    /// Pops a function and pushes the `bool` of whether it is a
    /// [`ValueKind::BuiltinMethod`], or an adapter that calls one.
    pub fn is_builtin_method(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        self.unwrap(m, f);
        let func = match self.is_builtin_method {
            Some(func) => func,
            None => {
                let func = add_is_one_of(m, self.builtin_methods.iter().map(|(ty, _)| *ty));
                self.is_builtin_method = Some(func);
                func
            }
        };
        f.ins().call(func);
    }

    fn func_eq(&mut self, m: &mut ModuleState) -> FuncIdx {
        if let Some(func) = self.func_eq {
            return func;
        }
        let unwrap = self.unwrap_func(m);
        let func = self.add_func_eq(m, unwrap);
        self.func_eq = Some(func);
        func
    }

    /// Pops a uniform value and pushes the function that it calls when it
    /// is an adapter, or the value itself otherwise.
    pub fn unwrap(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        if self.adapters.is_empty() {
            return;
        }
        let func = self.unwrap_func(m);
        f.ins().call(func);
    }

    fn unwrap_func(&mut self, m: &mut ModuleState) -> FuncIdx {
        if let Some(func) = self.unwrap {
            return func;
        }
        let func = self.add_unwrap(m);
        self.unwrap = Some(func);
        func
    }

    /// Defines the function that gives the function that an adapter calls,
    /// through any number of adapters, and any other value as it is.
    fn add_unwrap(&self, m: &mut ModuleState) -> FuncIdx {
        let ty = m.func_type(&[UNIFORM], &[UNIFORM]);
        let mut f = FuncState::new(1);
        let value = f.param(0);
        let unwrap = f.loop_(BlockType::Empty);
        for (adapter, field) in &self.adapters {
            f.ins().local_get(value).ref_test(adapter.heap_type());
            f.if_(BlockType::Empty);
            f.ins()
                .local_get(value)
                .ref_cast(adapter.heap_type(), false)
                .struct_get(*adapter, *field)
                .local_set(value);
            f.br(unwrap);
            f.end();
        }
        f.end();
        f.ins().local_get(value);
        m.add_func(ty, f.finish())
    }

    /// Defines the function that tells whether two values are equal when
    /// one of them may be a function. An adapter is equal to the function
    /// that it calls, which `unwrap` gives. Two bound methods are equal
    /// when they hold the same object and the same name, as the class of
    /// the object fixes the method, and any other value is equal to itself
    /// alone.
    fn add_func_eq(&self, m: &mut ModuleState, unwrap: FuncIdx) -> FuncIdx {
        let ty = m.func_type(&[UNIFORM, UNIFORM], &[ValType::I32]);
        let mut f = FuncState::new(2);
        let (a, b) = (f.param(0), f.param(1));
        for value in [a, b] {
            f.ins().local_get(value).call(unwrap).local_set(value);
        }
        let mut parts = Vec::new();
        for (value, other) in [(a, b), (b, a)] {
            let (object, name) = (f.local(UNIFORM), f.local(self.int.val_type()));
            let found = f.block(BlockType::Empty);
            for &(bound, first) in &self.bound {
                f.ins().local_get(value).ref_test(bound.heap_type());
                f.if_(BlockType::Empty);
                for (field, local) in [(first, object), (first + 1, name)] {
                    f.ins()
                        .local_get(value)
                        .ref_cast(bound.heap_type(), false)
                        .struct_get(bound, field)
                        .local_set(local);
                }
                f.br(found);
                f.end();
            }
            // A value that is no bound method is equal to itself alone.
            f.ins().local_get(value).local_get(other).ref_eq().return_();
            f.end();
            parts.push((object, name));
        }
        let [(a_object, a_name), (b_object, b_name)] = parts[..] else {
            unreachable!("two values");
        };
        f.ins()
            .local_get(a_object)
            .local_get(b_object)
            .ref_eq()
            .local_get(a_name)
            .local_get(b_name)
            .i32_eq()
            .i32_and();
        m.add_func(ty, f.finish())
    }

    /// Raises the exception of `message`.
    pub fn raise(&mut self, m: &mut ModuleState, f: &mut FuncState, message: &Message) {
        self.exc.raise(m, &mut self.str, f, message);
    }

    /// Defines the functions that read the struct of an exception, with the
    /// classes and the functions of `exceptions.py` that `raising` names.
    /// `index` gives the index of a function of the program.
    pub fn link_exceptions(
        &mut self,
        m: &mut ModuleState,
        host: &Host,
        raising: &Raising,
        index: impl Fn(FuncId) -> FuncIdx,
    ) {
        let raisable = Raisable {
            ty: self.layout.class(raising.root),
            traceback: self.layout.traceback(raising.root),
            context: self.layout.context(raising.root),
            hint: self.layout.hint(raising.root),
            cause: (self.layout.is_chained()).then(|| {
                let root = raising.root;
                (self.layout.cause(root), self.layout.suppress(root))
            }),
            cycles: raising.context_written,
            limit: self.layout.id(raising.limit),
            last_line: index(raising.last_line),
            uncaught_line: index(raising.uncaught_line),
            exit: (raising.exit).map(|(class, code)| SystemExit {
                ids: self.layout.ids(class),
                ty: self.layout.class(class),
                code: index(code),
            }),
            hint_call: (raising.hint).map(|(ty, call)| (self.func_value(ty), index(call))),
            news: (raising.news.iter())
                .map(|(class, func)| (*class, index(*func)))
                .collect(),
        };
        self.exc.link(m, host, &mut self.str, raisable);
    }

    /// Pops an error of WASI and raises its `OSError`.
    pub fn raise_os_error(&self, f: &mut FuncState) {
        self.exc.raise_os_error(f);
    }

    /// Pops an exception of the prelude and raises it.
    pub fn throw(&self, f: &mut FuncState) {
        self.exc.throw(f);
    }

    /// Pushes the exception that the innermost handler that runs handles,
    /// or null.
    pub fn handled(&self, f: &mut FuncState) {
        self.exc.handled(f);
    }

    /// Pops an exception, or null, as the exception that the innermost
    /// handler that runs handles.
    pub fn set_handled(&self, f: &mut FuncState) {
        self.exc.set_handled(f);
    }

    /// Pops a `str`, which may be null, and raises an exception of `class`
    /// with it as the text of the argument.
    pub fn raise_text(&self, m: &mut ModuleState, f: &mut FuncState, class: Class) {
        self.exc.raise_text(m, f, class);
    }

    /// Pops the text of an exception of `class` and its hint, a `str`, a
    /// function that gives one, or null when empty, and raises the
    /// exception.
    pub fn raise_hinted(&self, m: &mut ModuleState, f: &mut FuncState, class: Class) {
        self.exc.raise_hinted(m, f, class);
    }

    /// Pushes the `str` with the text `s`.
    pub fn str_literal(&mut self, m: &mut ModuleState, f: &mut FuncState, s: &str) {
        self.str.literal(m, f, s);
    }

    pub fn int_literal(&self, f: &mut FuncState, value: i32) {
        self.int.literal(f, value);
    }

    pub fn float_literal(&self, f: &mut FuncState, value: f64) {
        self.float.literal(f, value);
    }

    pub fn bool_literal(&self, f: &mut FuncState, value: bool) {
        f.ins().i32_const(i32::from(value));
    }

    /// Pops a value of `rep` and pushes its truth as a `bool`. `None` is
    /// false, and an object of a union is true.
    pub fn truth(&mut self, m: &mut ModuleState, f: &mut FuncState, rep: Rep) {
        match rep {
            Rep::Int => self.int.truth(f),
            Rep::Bool => {}
            Rep::Str => self.str.truth(f),
            Rep::Float => self.float.truth(f),
            Rep::None => {
                f.ins().i32_const(0);
            }
            Rep::StrOrNone => {
                let value = f.temp(self.str.val_type(true));
                f.ins().local_tee(value).ref_is_null();
                f.if_(BlockType::Result(ValType::I32));
                f.ins().i32_const(0);
                f.else_();
                f.ins().local_get(value);
                self.str.truth(f);
                f.end();
                f.free(value);
            }
            Rep::Uniform => {
                let func = match self.truth_uniform {
                    Some(func) => func,
                    None => {
                        let func = self.add_truth_uniform(m);
                        self.truth_uniform = Some(func);
                        func
                    }
                };
                f.ins().call(func);
            }
            // A function is true.
            Rep::Object(_) | Rep::ObjectOrNone(_) | Rep::Func(_) => {
                f.ins().ref_is_null().i32_eqz();
            }
            Rep::I64 | Rep::I32 | Rep::Array(_) => unreachable!("the truth of {rep:?}"),
        }
    }

    /// Defines the function that gives the truth of a value of a union,
    /// after the test of its type.
    fn add_truth_uniform(&mut self, m: &mut ModuleState) -> FuncIdx {
        let ty = m.func_type(&[UNIFORM], &[ValType::I32]);
        let mut f = FuncState::new(1);
        let value = f.param(0);
        f.ins().local_get(value).ref_is_null();
        f.if_(BlockType::Empty);
        f.ins().i32_const(0).return_();
        f.end();
        let str = (Rep::Str, self.str.type_index().heap_type());
        for (rep, ty) in self.uniform.boxes(m).into_iter().chain([str]) {
            self.test_uniform(m, &mut f, value, rep, ty);
            f.if_(BlockType::Empty);
            f.ins().local_get(value);
            self.narrow(m, &mut f, Rep::Uniform, rep);
            self.truth(m, &mut f, rep);
            f.ins().return_();
            f.end();
        }
        f.ins().i32_const(1);
        m.add_func(ty, f.finish())
    }

    /// Pops an `int`, a `float` or a `bool`, as `rep` says, and pushes its
    /// `str`.
    pub fn str_of(&mut self, m: &mut ModuleState, f: &mut FuncState, rep: Rep) {
        match rep {
            Rep::Int => self.int.str(f, &self.str),
            Rep::Float => self.float.repr(m, f, &mut self.str),
            Rep::Bool => {
                f.if_(BlockType::Result(self.str.val_type(false)));
                self.str.literal(m, f, "True");
                f.else_();
                self.str.literal(m, f, "False");
                f.end();
            }
            Rep::Str
            | Rep::None
            | Rep::StrOrNone
            | Rep::Uniform
            | Rep::Object(_)
            | Rep::ObjectOrNone(_)
            | Rep::Array(_)
            | Rep::I64
            | Rep::I32
            | Rep::Func(_) => unreachable!("the str of {rep:?}"),
        }
    }

    /// Pops two `str`s and pushes the second one after the first.
    pub fn str_concat(&self, f: &mut FuncState) {
        self.str.concat(f);
    }

    /// Pops a `bool` and pushes its negation.
    pub fn bool_not(&self, f: &mut FuncState) {
        f.ins().i32_eqz();
    }

    /// Pops a `bool` and pushes it as an `int`.
    pub fn bool_as_int(&self, f: &mut FuncState) {
        self.int.bool_as_int(f);
    }

    /// Pops two `int`s and pushes the result of `op`.
    pub fn int_arith(&mut self, m: &mut ModuleState, f: &mut FuncState, op: ArithOp) {
        self.int.arith(m, f, &mut self.str, &self.exc, op);
    }

    /// Pops an `i64` and pushes it as an `int`. A value outside the range
    /// of an `int` stops the program.
    pub fn i64_as_int(&self, f: &mut FuncState) {
        self.int.i64_as_int(f);
    }

    /// Pops two `int`s, or two `bool`s, and pushes the result of `op`.
    pub fn int_bits(&self, f: &mut FuncState, op: BitOp) {
        self.int.bits(f, op);
    }

    /// Pops an `int` and pushes its absolute value.
    pub fn int_abs(&self, f: &mut FuncState) {
        self.int.abs(f);
    }

    /// Pushes the `gcd` of no `int`, which [`Reprs::gcd_step`] takes with
    /// one `int` more, and [`Reprs::gcd_end`] gives as an `int`.
    pub fn gcd_start(&self, f: &mut FuncState) {
        self.int.gcd_start(f);
    }

    /// Pops a `gcd` and an `int`, and pushes the `gcd` of both.
    pub fn gcd_step(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        self.int.gcd_step(m, f);
    }

    /// Pops a `gcd` and pushes it as an `int`, which stops the program when
    /// it does not fit.
    pub fn gcd_end(&self, f: &mut FuncState) {
        self.int.gcd_end(f);
    }

    /// Pushes the `lcm` of no `int`, before the steps of `math.lcm`.
    pub fn lcm_start(&self, f: &mut FuncState) {
        self.int.lcm_start(f);
    }

    /// Pops an `lcm` and an `int` and pushes the `lcm` of both.
    pub fn lcm_step(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        self.int.lcm_step(m, f);
    }

    /// Pops an `lcm` and pushes it as an `int`, which stops the program when
    /// it does not fit.
    pub fn lcm_end(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        self.int.lcm_end(m, f, &mut self.str, &self.exc);
    }

    /// Pops an `int` and an exponent that is not negative, and pushes the
    /// power.
    pub fn int_pow(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        self.int.pow(m, f, &mut self.str, &self.exc);
    }

    /// Pops `a`, `b` and `m`, three `int`s with an `m` that is not 0, and
    /// pushes `a * b % m`.
    pub fn int_mul_mod(&self, f: &mut FuncState) {
        self.int.mul_mod(f);
    }

    /// Pops `n` and `k` and pushes `math.comb(n, k)` or `math.perm(n, k)`,
    /// by `choice`, or raises the error of a negative `int` or of a result
    /// that does not fit.
    pub fn choose(&mut self, m: &mut ModuleState, f: &mut FuncState, choice: Choice) {
        self.int.choose(m, f, &mut self.str, &self.exc, choice);
    }

    /// Pops an `int` and a number of digits, and pushes the `int` rounded
    /// to those digits.
    pub fn int_round(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        self.int.round(m, f);
    }

    /// Pops an `int` and pushes it as a `float`.
    pub fn int_as_float(&self, f: &mut FuncState) {
        self.int.as_i32(f);
        self.float.convert_i32(f);
    }

    /// Pops a `float` and pushes it as an `int`, without the fraction, or
    /// raises the error of a value that is not a number, is infinite or
    /// does not fit.
    pub fn float_as_int(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        self.int.convert_f64(m, f, &mut self.str, &self.exc);
    }

    /// Pops two `float`s and pushes the result of `op`.
    pub fn float_arith(&self, f: &mut FuncState, op: FloatOp) {
        self.float.arith(f, op);
    }

    /// Pops two `float`s and pushes the result of `op`, or raises
    /// `ZeroDivisionError` when the divisor is 0.
    pub fn float_div(&mut self, m: &mut ModuleState, f: &mut FuncState, op: DivOp) {
        self.float.div(m, f, &mut self.str, &self.exc, op);
    }

    /// Pops two `float`s and pushes the first to the power of the second,
    /// or raises the error of CPython.
    pub fn float_pow(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        self.float.pow(m, f, &mut self.str, &self.exc);
    }

    /// Pops a `float` and pushes its negation.
    pub fn float_neg(&self, f: &mut FuncState) {
        self.float.neg(f);
    }

    pub fn float_abs(&self, f: &mut FuncState) {
        self.float.abs(f);
    }

    /// Pops `x` and `y` and pushes `func` of them.
    pub fn float2_call(&self, m: &mut ModuleState, f: &mut FuncState, func: FloatFunc2) {
        self.float.float2_call(m, f, func);
    }

    pub fn float_round(&self, f: &mut FuncState) {
        self.float.round(f);
    }

    /// Pops a `float` and pushes `func` of it, or raises the error of
    /// CPython.
    pub fn math_call(&mut self, m: &mut ModuleState, f: &mut FuncState, func: MathFunc) {
        self.float.math_call(m, f, &mut self.str, &self.exc, func);
    }

    /// Pops `x` and `y` and pushes `func` of them, or raises the error of
    /// CPython.
    pub fn math2_call(&mut self, m: &mut ModuleState, f: &mut FuncState, func: MathFunc2) {
        self.float.math2_call(m, f, &mut self.str, &self.exc, func);
    }

    /// Pops `x`, `y` and `z` and pushes `math.fma(x, y, z)`, or raises the
    /// error of CPython.
    pub fn fma(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        self.float.fma(m, f, &mut self.str, &self.exc);
    }

    /// Pops `x`, `y` and `z` and pushes the `fma` of C of them, which never
    /// raises.
    pub fn c_fma(&self, m: &mut ModuleState, f: &mut FuncState) {
        self.float.c_fma(m, f);
    }

    /// Pops a `float` and an `int` and pushes `math.ldexp` of them, or
    /// raises `OverflowError` for a result too large for a `float`.
    pub fn ldexp(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        self.int.as_i32(f);
        self.float.ldexp(m, f, &mut self.str, &self.exc);
    }

    /// Pops `x` and a base and pushes `math.log(x, base)`, or raises the
    /// error of CPython.
    pub fn log_base(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        self.float.log_base(m, f, &mut self.str, &self.exc);
    }

    /// Pops `x` and `y` and pushes `math.fmod(x, y)`, or raises the error
    /// of CPython.
    pub fn fmod(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        self.float.fmod(m, f, &mut self.str, &self.exc);
    }

    /// Pops `a`, `b`, `rel_tol` and `abs_tol` and pushes the `bool` of
    /// `math.isclose`, or raises `ValueError` for a negative tolerance.
    pub fn isclose(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        self.float.isclose(m, f, &mut self.str, &self.exc);
    }

    /// Pops a `float` and pushes its square root, or raises `ValueError`
    /// when it is below 0. `-0.0` and `nan` are not below 0.
    pub fn float_sqrt(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        let x = f.temp(self.float.val_type());
        f.ins().local_tee(x);
        self.float.literal(f, 0.0);
        self.float.compare(f, CmpOp::Lt);
        f.if_(BlockType::Empty);
        self.raise(m, f, &MATH_DOMAIN_ERROR);
        f.end();
        f.ins().local_get(x);
        f.free(x);
        self.float.sqrt(f);
    }

    pub fn float_floor(&self, f: &mut FuncState) {
        self.float.floor(f);
    }

    pub fn float_ceil(&self, f: &mut FuncState) {
        self.float.ceil(f);
    }

    /// Pops a `float` and an `int`, and pushes the `float` rounded to that
    /// many digits, or raises `OverflowError`.
    pub fn float_round_digits(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        self.int.as_i32(f);
        self.float.round_digits(m, f, &mut self.str, &self.exc);
    }

    /// Pops a `str` and pushes its number of code points as an `int`.
    pub fn len(&self, f: &mut FuncState) {
        self.str.len(f);
        self.int.len_as_int(f);
    }

    /// Pops an array and pushes its length as an `int`. An `int` gave the
    /// length.
    pub fn array_len(&self, f: &mut FuncState) {
        f.ins().array_len();
        self.int.small_as_int(f);
    }

    /// Pops an `int` length and pushes a new array of the type `rep` with
    /// that many items, each the default of its rep.
    pub fn array_new(&self, f: &mut FuncState, rep: Rep) {
        self.int.as_i32(f);
        f.ins()
            .array_new_default(self.array.array_type(array_index(rep)));
    }

    /// Pops an `i32` count of bytes and pushes it as an `int`.
    pub fn byte_count(&self, f: &mut FuncState) {
        self.int.small_as_int(f);
    }

    /// Pops an `int` offset and pushes the byte at `free` plus the offset,
    /// as an `int`.
    pub fn memory_byte(&self, f: &mut FuncState, free: i32) {
        self.int.as_i32(f);
        f.ins().i32_load8_u(MemArg {
            offset: u64::try_from(free).expect("a positive address"),
            align: 0,
            target: MemArgTarget::Memory(0),
            ordering: None,
        });
        self.int.small_as_int(f);
    }

    /// Pops an array of `rep`, an `int` start and an `int` count, and drops
    /// the references of that many items from the start. An array of items
    /// without a reference stays as it is.
    pub fn array_clear(&self, f: &mut FuncState, rep: Rep) {
        let count = f.temp(ValType::I32);
        self.int.as_i32(f);
        f.ins().local_set(count);
        self.int.as_i32(f);
        f.ins().local_get(count);
        f.free(count);
        self.array.clear(f, array_index(rep), self.item_null(rep));
    }

    /// The null of the items of an array of `rep` when they are
    /// references, and `None` otherwise.
    fn item_null(&self, rep: Rep) -> Option<HeapType> {
        let item = self.array_items.get(array_index(rep));
        match self.local_type(*item.expect("a type of array of the program")) {
            Some(ValType::Ref(ty)) => Some(ty.heap_type),
            _ => None,
        }
    }

    /// Pops an `int` index and pushes it as the `i32` that an array takes.
    pub fn index_of(&self, f: &mut FuncState) {
        self.int.as_i32(f);
    }

    /// Pops an array of `array` and an index of [`Self::index_of`], and
    /// pushes the item at the index, of `rep`.
    pub fn array_item(&self, f: &mut FuncState, array: Rep, rep: Rep) {
        self.array.item(f, array_index(array));
        // An array holds an item in the form of a local.
        non_null(f, rep);
    }

    /// Pops an array of `rep`, an index of [`Self::index_of`] and an item,
    /// and sets the item of the array at the index.
    pub fn set_array_item(&self, f: &mut FuncState, rep: Rep) {
        self.array.set_item(f, array_index(rep));
    }

    /// Pops an array of `rep`, an `i32` index, another array of `rep`, an
    /// `i32` index and an `i32` count, and copies that many items of the
    /// second array to the first one.
    pub fn copy_array_items(&self, f: &mut FuncState, rep: Rep) {
        self.array.copy_items(f, array_index(rep));
    }

    /// Starts a literal of the type `array` with `count` items, as
    /// [`ArrayRepr::begin_literal`] says.
    pub fn begin_literal(
        &self,
        f: &mut FuncState,
        array: ArrayId,
        count: usize,
    ) -> Option<LocalIdx> {
        self.array.begin_literal(f, array.index(), count)
    }

    /// Comes before the item at `index` of a literal.
    pub fn before_item(&self, f: &mut FuncState, local: Option<LocalIdx>, index: usize) {
        self.array.before_item(f, local, index);
    }

    /// Comes after an item of a literal of the type `array`.
    pub fn after_item(&self, f: &mut FuncState, array: ArrayId, local: Option<LocalIdx>) {
        self.array.after_item(f, array.index(), local);
    }

    /// Pushes the array of a literal of the type `array` with `count`
    /// items.
    pub fn end_literal(
        &self,
        f: &mut FuncState,
        array: ArrayId,
        count: usize,
        local: Option<LocalIdx>,
    ) {
        self.array.end_literal(f, array.index(), count, local);
    }

    /// Pops a `str` and an `int`, and pushes the `str` repeated that many
    /// times. A result too long for memory raises `MemoryError`.
    pub fn str_repeat(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        self.int.as_i32(f);
        self.str.repeat(f);
        self.raise_if_null(m, f, &MEMORY_ERROR);
    }

    /// Marks that the tests run, so an exception from here on is not one of
    /// the body of the file.
    pub fn tests_run(&self, f: &mut FuncState) {
        self.exc.tests_run(f);
    }

    /// Opens the body of an example of a docstring, whose output goes to
    /// the buffer of `capture`. Returns the label that [`Self::end_example`]
    /// closes, and the label where an exception of the body goes, which a
    /// `br` with the exception takes too.
    pub fn begin_example(&self, f: &mut FuncState, capture: &Capture) -> Label {
        self.exc.begin_example(f, capture)
    }

    /// Closes the body of an example, and keeps what it wrote and the
    /// exception that ended it.
    pub fn end_example(
        &mut self,
        m: &mut ModuleState,
        f: &mut FuncState,
        capture: &Capture,
        done: Label,
    ) {
        self.exc.end_example(m, &mut self.str, f, capture, done);
    }

    /// Pushes what the last example wrote, as a `str`.
    pub fn captured(&self, f: &mut FuncState) {
        self.exc.captured(f);
    }

    /// Pushes the last line of the traceback of the exception of the last
    /// example, with its `\n`, or an empty `str`.
    pub fn captured_exception(&self, f: &mut FuncState) {
        self.exc.captured_exception(f);
    }

    /// Pops a `str` and writes it, as one call of `write` in CPython.
    pub fn str_write(&self, f: &mut FuncState) {
        self.str.write(f);
    }

    /// Pops an `int`, and ends the program with the exit code 0 when the
    /// `int` is 0, and with 1 otherwise.
    pub fn exit(&self, f: &mut FuncState) {
        self.int.as_i32(f);
        self.exc.exit(f);
    }

    /// Pops an `int` and pushes a new `str` of that many code points, each
    /// of them 0.
    pub fn str_new(&self, f: &mut FuncState) {
        self.int.as_i32(f);
        self.str.new_zeroed(f);
    }

    /// Pops a `str`, an `int` index in range and an `int` code point, and
    /// sets the code point of the `str` at the index.
    pub fn str_set(&self, f: &mut FuncState) {
        // An `int` is the `i32` that the `str` holds for a code point, and
        // that an index is.
        self.str.set(f);
    }

    /// Pops a `str` and an `int` index in range, and pushes the code point
    /// at the index as an `int`.
    pub fn code_point(&self, f: &mut FuncState) {
        self.int.as_i32(f);
        self.str.get(f);
        self.int.small_as_int(f);
    }

    /// Pops a finite `float`, a mode and a number, two `int`s, and pushes
    /// the digits of the `float` that `f64_digits` gives for them.
    pub fn float_digits(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        // The two `int`s are on top, and each is its `i32`.
        self.int.as_i32(f);
        self.float.digits(m, f, &mut self.str);
    }

    /// Pops a `str` of ASCII in the form of a `float` of Python without
    /// underscores, and pushes its `float`.
    pub fn parse_float(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        self.float.parse(m, f, &self.str);
    }

    /// Pops an `int` and pushes it as an `i64`.
    pub fn int_as_i64(&self, f: &mut FuncState) {
        self.int.as_i32(f);
        f.ins().i64_extend_i32_s();
    }

    /// Pops an `int` and pushes it as an `i32`.
    pub fn int_as_i32(&self, f: &mut FuncState) {
        self.int.as_i32(f);
    }

    /// Pops a value of `rep` and pushes its `hash`, an `i64`, as CPython
    /// gives it. `None` has no value to pop.
    pub fn hash(&mut self, m: &mut ModuleState, f: &mut FuncState, rep: Rep) {
        match rep {
            // An `int` is its own hash, except -1, which CPython keeps for
            // an error. `x - (x == -1)` takes -1 to -2.
            Rep::Int => {
                self.int.as_i32(f);
                let x = f.temp(ValType::I32);
                f.ins()
                    .local_tee(x)
                    .local_get(x)
                    .i32_const(-1)
                    .i32_eq()
                    .i32_sub()
                    .i64_extend_i32_s();
                f.free(x);
            }
            Rep::Bool => {
                f.ins().i64_extend_i32_u();
            }
            Rep::None => {
                f.ins().i64_const(NONE_HASH);
            }
            Rep::Float => {
                let builtin = m.builtin("f64_hash");
                f.ins().call(builtin);
            }
            Rep::Str => self.str.hash(m, f),
            Rep::StrOrNone => {
                let value = f.temp(self.str.val_type(true));
                f.ins().local_tee(value).ref_is_null();
                f.if_(BlockType::Result(ValType::I64));
                f.ins().i64_const(NONE_HASH);
                f.else_();
                f.ins().local_get(value).ref_as_non_null();
                self.str.hash(m, f);
                f.end();
                f.free(value);
            }
            Rep::Uniform => {
                let func = match self.hash_uniform {
                    Some(func) => func,
                    None => {
                        let func = self.add_hash_uniform(m);
                        self.hash_uniform = Some(func);
                        func
                    }
                };
                f.ins().call(func);
            }
            _ => unreachable!("the hash of {rep:?}"),
        }
    }

    /// Defines the function that gives the `hash` of a value of a union
    /// that is `None`, a number, a `str` or a function. The lowering tests the classes
    /// of an object before it.
    fn add_hash_uniform(&mut self, m: &mut ModuleState) -> FuncIdx {
        let ty = m.func_type(&[UNIFORM], &[ValType::I64]);
        let mut f = FuncState::new(1);
        let value = f.param(0);
        f.ins().local_get(value).ref_is_null();
        f.if_(BlockType::Empty);
        f.ins().i64_const(NONE_HASH).return_();
        f.end();
        let str = (Rep::Str, self.str.type_index().heap_type());
        for (rep, ty) in self.uniform.boxes(m).into_iter().chain([str]) {
            self.test_uniform(m, &mut f, value, rep, ty);
            f.if_(BlockType::Empty);
            f.ins().local_get(value);
            self.narrow(m, &mut f, Rep::Uniform, rep);
            self.hash(m, &mut f, rep);
            f.ins().return_();
            f.end();
        }
        if self.func_identity {
            self.hash_func(m, &mut f, value);
        }
        f.ins().unreachable();
        m.add_func(ty, f.finish())
    }

    /// Returns the `hash` of the uniform value in `value` when it is a
    /// function. Two functions that [`Self::add_func_eq`] says are equal
    /// have the same `hash`: a bound method takes it from the identity of
    /// its object and from its name, and any other function from an
    /// identity of its own.
    fn hash_func(&mut self, m: &mut ModuleState, f: &mut FuncState, value: LocalIdx) {
        f.ins().local_get(value);
        self.unwrap(m, f);
        f.ins().local_set(value);
        for (bound, first) in self.bound.clone() {
            f.ins().local_get(value).ref_test(bound.heap_type());
            f.if_(BlockType::Empty);
            let field = |f: &mut FuncState, field| {
                f.ins()
                    .local_get(value)
                    .ref_cast(bound.heap_type(), false)
                    .struct_get(bound, field);
            };
            field(f, first);
            self.identity(m, f, Rep::Uniform);
            self.int.as_i32(f);
            f.ins().i64_extend_i32_s().i64_const(31).i64_mul();
            field(f, first + 1);
            self.int.as_i32(f);
            f.ins().i64_extend_i32_s().i64_add().return_();
            f.end();
        }
        // A value of a type with defaults is one of the type without them.
        let roots: BTreeSet<usize> = self.func_roots.iter().copied().collect();
        for root in roots {
            let ty = self.func_value(FuncTypeId::new(root));
            let identity = self.add_identity(m, ty, Self::FUNC_IDENTITY);
            f.ins().local_get(value).ref_test(ty.heap_type());
            f.if_(BlockType::Empty);
            f.ins()
                .local_get(value)
                .ref_cast(ty.heap_type(), false)
                .call(identity);
            self.int.as_i32(f);
            f.ins().i64_extend_i32_u().return_();
            f.end();
        }
    }

    /// Pops an `int`, a code point, and pushes the `int` of its value as a
    /// decimal digit, or -1.
    pub fn decimal_value(&self, m: &mut ModuleState, f: &mut FuncState) {
        self.int.as_i32(f);
        let builtin = m.builtin("str_decimal_value");
        f.ins().call(builtin);
        self.int.small_as_int(f);
    }

    /// Pops an `int`, a code point, and pushes the `bool` of whether it is
    /// in `set`.
    pub fn code_point_is(&self, m: &mut ModuleState, f: &mut FuncState, set: CodePointSet) {
        self.int.as_i32(f);
        let builtin = m.builtin(set.builtin());
        f.ins().call(builtin);
    }

    /// Pops two `int`, a code point and an index, and pushes the `int` of
    /// the code point at the index of the mapping `case` of the code point,
    /// or -1 past its end.
    pub fn case_at(&self, m: &mut ModuleState, f: &mut FuncState, case: Case) {
        self.int.as_i32(f);
        let index = f.temp(ValType::I32);
        f.ins().local_set(index);
        self.int.as_i32(f);
        f.ins().local_get(index);
        f.free(index);
        let builtin = m.builtin(case.builtin());
        f.ins().call(builtin);
        self.int.small_as_int(f);
    }

    /// Pops an `int`, the `stop` of a slice, and pushes it as
    /// [`Self::str_slice`] takes it.
    pub fn slice_stop(&self, f: &mut FuncState) {
        self.int.as_i32(f);
    }

    /// Pushes the `stop` of a slice that goes to the end of the `str`, as
    /// [`Self::str_slice`] takes it. No `str` is longer than this `stop`.
    pub fn slice_to_the_end(&self, f: &mut FuncState) {
        f.ins().i32_const(i32::MAX);
    }

    /// Pops a `str`, an `int` `start` and a `stop`, and pushes the slice of
    /// the `str` between the two.
    /// Pops a `str` and pushes the `bool` of whether it is a member of a
    /// `StrEnum`.
    pub fn is_own_str(&self, f: &mut FuncState) {
        self.str.is_own(f);
    }

    /// Pops a `str` and pushes it, or a copy of it when it is a member of a
    /// `StrEnum`.
    pub fn plain(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        self.str.plain(m, f);
    }

    pub fn str_slice(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        let stop = f.temp(ValType::I32);
        f.ins().local_set(stop);
        self.int.as_i32(f);
        f.ins().local_get(stop);
        f.free(stop);
        self.str.slice(m, f);
    }

    /// Pops a `str` and an `int`, and pushes the code point at that index
    /// as a `str`. An index out of range raises `IndexError`.
    pub fn str_index(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        self.int.as_i32(f);
        self.str.index(f);
        self.raise_if_null(m, f, &STR_INDEX_OUT_OF_RANGE);
    }

    /// Raises an exception with `message` when the `str` on the stack is
    /// null, and leaves it as a `str` otherwise.
    fn raise_if_null(&mut self, m: &mut ModuleState, f: &mut FuncState, message: &Message) {
        let result = f.temp(self.str.val_type(true));
        f.ins().local_tee(result).ref_is_null();
        f.if_(BlockType::Empty);
        self.raise(m, f, message);
        f.end();
        self.load(f, Rep::Str, result);
        f.free(result);
    }

    /// Pops two values of `rep` and pushes the `bool` of `op`.
    pub fn compare(&mut self, m: &mut ModuleState, f: &mut FuncState, rep: Rep, op: CmpOp) {
        match rep {
            Rep::Uniform => {
                let compare = self.compare_uniform(m);
                f.ins().call(compare);
                // -1, 0 and 1 are the order, and 2 is no order.
                let mut ins = f.ins();
                match op {
                    CmpOp::Eq => ins.i32_eqz(),
                    CmpOp::Ne => ins.i32_const(0).i32_ne(),
                    CmpOp::Lt => ins.i32_const(-1).i32_eq(),
                    CmpOp::Gt => ins.i32_const(1).i32_eq(),
                    CmpOp::Le => ins.i32_const(1).i32_add().i32_const(1).i32_le_u(),
                    CmpOp::Ge => ins.i32_const(1).i32_le_u(),
                };
            }
            Rep::Int => self.int.compare(f, op),
            // `a op b` is `compare(a, b) op 0`.
            Rep::Str => {
                self.str.compare(f);
                self.int.literal(f, 0);
                self.int.compare(f, op);
            }
            Rep::Float => self.float.compare(f, op),
            // `False` and `True` are the `i32` 0 and 1.
            Rep::Bool => {
                let mut ins = f.ins();
                match op {
                    CmpOp::Eq => ins.i32_eq(),
                    CmpOp::Ne => ins.i32_ne(),
                    CmpOp::Lt => ins.i32_lt_u(),
                    CmpOp::Le => ins.i32_le_u(),
                    CmpOp::Gt => ins.i32_gt_u(),
                    CmpOp::Ge => ins.i32_ge_u(),
                };
            }
            Rep::Func(_) => {
                let eq = self.func_eq(m);
                f.ins().call(eq);
                match op {
                    CmpOp::Eq => {}
                    CmpOp::Ne => {
                        f.ins().i32_eqz();
                    }
                    _ => unreachable!("an order of functions"),
                }
            }
            // A member of an `Enum` is equal to itself alone.
            Rep::Object(_) | Rep::ObjectOrNone(_) => {
                let mut ins = f.ins();
                match op {
                    CmpOp::Eq => ins.ref_eq(),
                    CmpOp::Ne => ins.ref_eq().i32_eqz(),
                    _ => unreachable!("an order of objects"),
                };
            }
            Rep::None | Rep::StrOrNone | Rep::Array(_) | Rep::I64 | Rep::I32 => {
                unreachable!("a comparison of {rep:?}")
            }
        }
    }

    /// Pops a value of `rep` and writes what `str` gives for it to the
    /// standard output. `None` has no value to pop.
    pub fn write(&mut self, m: &mut ModuleState, f: &mut FuncState, rep: Rep) {
        match rep {
            Rep::Int => self.int.write(f, &self.str),
            Rep::Float => self.float.write(m, f),
            Rep::Bool => {
                f.if_(BlockType::Empty);
                self.str.literal(m, f, "True");
                self.str.write(f);
                f.else_();
                self.str.literal(m, f, "False");
                self.str.write(f);
                f.end();
            }
            Rep::Str => self.str.write(f),
            Rep::StrOrNone => {
                let value = f.temp(self.str.val_type(true));
                f.ins().local_tee(value).ref_is_null();
                f.if_(BlockType::Empty);
                self.write(m, f, Rep::None);
                f.else_();
                f.ins().local_get(value).ref_as_non_null();
                self.str.write(f);
                f.end();
                f.free(value);
            }
            Rep::Uniform => {
                let write = match self.write_uniform {
                    Some(write) => write,
                    None => {
                        let write = self.add_write_uniform(m);
                        self.write_uniform = Some(write);
                        write
                    }
                };
                f.ins().call(write);
            }
            Rep::None => {
                self.str.literal(m, f, "None");
                self.str.write(f);
            }
            // An object may be null.
            Rep::Object(class) | Rep::ObjectOrNone(class) => {
                let value = f.temp(self.class(class).ref_to(true));
                f.ins().local_tee(value).ref_is_null();
                f.if_(BlockType::Empty);
                self.write(m, f, Rep::None);
                f.else_();
                f.ins().local_get(value).call(self.class_str(class));
                self.str.write(f);
                f.end();
                f.free(value);
            }
            Rep::I64 | Rep::I32 | Rep::Array(_) => unreachable!("the prelude writes no {rep:?}"),
            Rep::Func(_) => unreachable!("a write of a function"),
        }
    }

    /// The function that gives the `str` of an object of `class`.
    fn class_str(&self, class: ClassId) -> FuncIdx {
        self.class_strs
            .get(class.index())
            .copied()
            .flatten()
            .expect("the str of a class whose objects the program writes")
    }

    /// Defines the function that compares two values of a union. It gives
    /// -1, 0 or 1 as the first value comes before, with or after the
    /// second, and 2 when they have no order. An object is equal to itself
    /// alone, and has no order with any value. Two numbers compare as
    /// `float`s, which is exact for an `int` of 31 bits, and a NaN has no
    /// order. Two `str`s compare by their code points. `None` is equal to
    /// `None` alone, and a number and a `str` have no order. The checker
    /// rejects an order between values without one, so only `==` and `!=`
    /// see a 2 that is not a NaN.
    fn compare_uniform(&mut self, m: &mut ModuleState) -> FuncIdx {
        if let Some(compare) = self.compare_uniform {
            return compare;
        }
        let compare = self.add_compare_uniform(m);
        self.compare_uniform = Some(compare);
        compare
    }

    /// Pops two uniform values and pushes the `bool` of whether they are
    /// equal. Two objects of a class of `eqs` go to the function beside the
    /// class, which may raise, and the rest compare as `==` of a uniform
    /// value does.
    pub fn uniform_eq(
        &mut self,
        m: &mut ModuleState,
        f: &mut FuncState,
        eqs: Vec<(ClassId, FuncIdx)>,
    ) {
        let func = match self.uniform_eqs.get(&eqs) {
            Some(func) => *func,
            None => {
                let func = self.add_uniform_eq(m, &eqs);
                self.uniform_eqs.insert(eqs, func);
                func
            }
        };
        f.ins().call(func);
    }

    /// A new temporary with the id of the class of the uniform value in
    /// `value`, or -1 for a value that is no object.
    fn uniform_id(&self, f: &mut FuncState, value: LocalIdx) -> LocalIdx {
        let id = f.temp(ValType::I32);
        f.ins().local_get(value);
        dispatch::class_id(f, &self.layout, Rep::Uniform, false);
        f.ins().local_set(id);
        id
    }

    /// Runs the arm of `arm` for the class at its place in `classes` when
    /// the value in `b` is an object of the class whose id `id` holds, and
    /// that class is exactly one of `classes`, and goes on otherwise.
    fn same_class(
        &self,
        f: &mut FuncState,
        (id, b): (LocalIdx, LocalIdx),
        classes: &[ClassId],
        arm: &mut dyn FnMut(&mut FuncState, usize),
    ) {
        f.ins().local_get(id).local_get(b);
        dispatch::class_id(f, &self.layout, Rep::Uniform, false);
        f.ins().i32_eq();
        f.if_(BlockType::Empty);
        f.ins().local_get(id);
        let ids = self.layout.ids_of(classes.iter().copied());
        dispatch::by_id(f, &ids, false, arm);
        f.end();
    }

    fn add_uniform_eq(&mut self, m: &mut ModuleState, eqs: &[(ClassId, FuncIdx)]) -> FuncIdx {
        let uniform = UNIFORM;
        let ty = m.func_type(&[uniform, uniform], &[ValType::I32]);
        let mut f = FuncState::new(2);
        let (a, b) = (f.param(0), f.param(1));
        let classes: Vec<ClassId> = eqs.iter().map(|(class, _)| *class).collect();
        let id = self.uniform_id(&mut f, a);
        self.same_class(&mut f, (id, b), &classes, &mut |f, i| {
            let (class, eq) = *eqs.get(i).expect("a class of an arm");
            for value in [a, b] {
                f.ins().local_get(value);
                dispatch::as_exact(f, &self.layout, class);
            }
            f.ins().call(eq).return_();
        });
        f.free(id);
        let compare = self.compare_uniform(m);
        f.ins().local_get(a).local_get(b).call(compare).i32_eqz();
        m.add_func(ty, f.finish())
    }

    fn add_compare_uniform(&mut self, m: &mut ModuleState) -> FuncIdx {
        let uniform = UNIFORM;
        let ty = m.func_type(&[uniform, uniform], &[ValType::I32]);
        let mut f = FuncState::new(2);
        let (a, b) = (f.param(0), f.param(1));
        let unordered = 2;
        f.ins()
            .local_get(a)
            .ref_is_null()
            .local_get(b)
            .ref_is_null()
            .i32_or();
        f.if_(BlockType::Empty);
        f.ins()
            .local_get(a)
            .ref_is_null()
            .local_get(b)
            .ref_is_null()
            .i32_and()
            .i32_eqz()
            .i32_const(unordered)
            .i32_mul()
            .return_();
        f.end();
        let str = self.str.type_index().heap_type();
        f.ins().local_get(a).ref_test(str);
        f.ins().local_get(b).ref_test(str);
        f.ins().i32_add();
        let strs = f.temp(ValType::I32);
        f.ins().local_tee(strs).i32_const(1).i32_eq();
        f.if_(BlockType::Empty);
        f.ins().i32_const(unordered).return_();
        f.end();
        f.ins().local_get(strs).i32_const(2).i32_eq();
        f.if_(BlockType::Empty);
        f.ins().local_get(a);
        self.narrow(m, &mut f, Rep::Uniform, Rep::Str);
        f.ins().local_get(b);
        self.narrow(m, &mut f, Rep::Uniform, Rep::Str);
        self.str.compare(&mut f);
        f.ins().return_();
        f.end();
        f.free(strs);
        // Two objects of a copy, as two `dict`s of the same types, compare
        // with the `__eq__` of the copy.
        let classes: Vec<ClassId> = self.copy_eqs.iter().map(|(class, _)| *class).collect();
        let id = self.uniform_id(&mut f, a);
        self.same_class(&mut f, (id, b), &classes, &mut |f, i| {
            let (class, eq) = *self.copy_eqs.get(i).expect("a class of an arm");
            f.ins().local_get(a);
            dispatch::as_exact(f, &self.layout, class);
            f.ins()
                .local_get(b)
                .call(eq)
                .i32_eqz()
                .i32_const(unordered)
                .i32_mul()
                .return_();
        });
        // A tuple on the left compares with any value, as a tuple of
        // another class with the same items is equal to it.
        f.ins().local_get(id);
        f.free(id);
        let ids = (self.layout).ids_of(self.tuple_eqs.iter().map(|(class, _)| *class));
        dispatch::by_id(&mut f, &ids, false, &mut |f, i| {
            let (class, eq) = *self.tuple_eqs.get(i).expect("a class of an arm");
            f.ins().local_get(a);
            dispatch::as_exact(f, &self.layout, class);
            f.ins()
                .local_get(b)
                .call(eq)
                .i32_eqz()
                .i32_const(unordered)
                .i32_mul()
                .return_();
        });
        // An object is equal to itself alone, and a bound method to one of
        // the same object and name.
        let boxes = self.uniform.boxes(m);
        for value in [a, b] {
            for (i, (rep, _)) in boxes.iter().enumerate() {
                self.test_box(m, &mut f, value, *rep);
                if i > 0 {
                    f.ins().i32_or();
                }
            }
        }
        f.ins().i32_and().i32_eqz();
        f.if_(BlockType::Empty);
        let eq = self.func_eq(m);
        f.ins()
            .local_get(a)
            .local_get(b)
            .call(eq)
            .i32_eqz()
            .i32_const(unordered)
            .i32_mul()
            .return_();
        f.end();
        let (x, y) = (f.temp(ValType::F64), f.temp(ValType::F64));
        for (value, number) in [(a, x), (b, y)] {
            self.uniform_as_f64(m, &mut f, value);
            f.ins().local_set(number);
        }
        f.ins().local_get(x).local_get(y).f64_lt();
        f.if_(BlockType::Empty);
        f.ins().i32_const(-1).return_();
        f.end();
        f.ins().local_get(x).local_get(y).f64_gt();
        f.if_(BlockType::Empty);
        f.ins().i32_const(1).return_();
        f.end();
        f.ins()
            .local_get(x)
            .local_get(y)
            .f64_eq()
            .i32_eqz()
            .i32_const(unordered)
            .i32_mul();
        m.add_func(ty, f.finish())
    }

    /// Pushes the number in `value`, a boxed `int`, `float` or `bool`, as
    /// an `f64`.
    fn uniform_as_f64(&mut self, m: &mut ModuleState, f: &mut FuncState, value: LocalIdx) {
        let mut ends = 0;
        for (rep, _) in self.uniform.boxes(m) {
            if rep == Rep::Float {
                continue;
            }
            self.test_box(m, f, value, rep);
            f.if_(BlockType::Result(ValType::F64));
            f.ins().local_get(value);
            self.narrow(m, f, Rep::Uniform, rep);
            if rep == Rep::Int {
                self.int.as_i32(f);
            }
            // `False` and `True` are the `i32` 0 and 1.
            f.ins().f64_convert_i32_s();
            f.else_();
            ends += 1;
        }
        f.ins().local_get(value);
        self.narrow(m, f, Rep::Uniform, Rep::Float);
        for _ in 0..ends {
            f.end();
        }
    }

    /// Defines the function that writes a value of a union, after the
    /// test of its type.
    fn add_write_uniform(&mut self, m: &mut ModuleState) -> FuncIdx {
        let classes = self.str_classes();
        self.add_uniform_dispatch(m, &[], classes, |reprs, m, f, rep| reprs.write(m, f, rep))
    }

    /// The classes with a function for the `str` of their objects. The
    /// `print` and the `str` of a union make it for each class in the type
    /// of the union.
    fn str_classes(&self) -> Vec<ClassId> {
        (0..self.layout.classes())
            .filter(|&i| self.class_strs.get(i).copied().flatten().is_some())
            .map(ClassId::new)
            .collect()
    }
}

/// The index of the type of an array of `rep`.
fn array_index(rep: Rep) -> usize {
    rep.array().expect("an array").index()
}

/// Pushes the null or the zero of `ty`, and an empty `str` of the array
/// `str` for a reference that is never null, which only a `str` is.
fn zero(ins: &mut Ins, ty: ValType, str: TypeIdx) {
    match ty {
        ValType::Ref(ty) if ty.nullable => {
            ins.ref_null(ty.heap_type);
        }
        ValType::Ref(_) => {
            ins.array_new_fixed(str, 0);
        }
        ValType::I32 => {
            ins.i32_const(0);
        }
        ValType::I64 => {
            ins.i64_const(0);
        }
        ValType::F64 => {
            ins.f64_const(0.0.into());
        }
        ty => unreachable!("a field of the type {ty:?}"),
    }
}

/// Pops a value of `rep` in the form of a local and pushes it in the form
/// of [`Reprs::value_type`], which is non-null for a `str`.
fn non_null(f: &mut FuncState, rep: Rep) {
    if rep == Rep::Str {
        f.ins().ref_as_non_null();
    }
}

/// Pops the `i32` address and the `i32` length of bytes in the memory, and
/// pushes a new array of the type `ty`, of `i32` items, with one of the
/// bytes in each item.
pub(super) fn bytes_from_memory(f: &mut FuncState, ty: TypeIdx) {
    let (address, len, array, i) = (
        f.temp(ValType::I32),
        f.temp(ValType::I32),
        f.temp(ty.ref_to(true)),
        f.temp(ValType::I32),
    );
    f.ins()
        .local_set(len)
        .local_set(address)
        .local_get(len)
        .array_new_default(ty)
        .local_set(array)
        .i32_const(0)
        .local_set(i);
    let done = f.block(BlockType::Empty);
    let again = f.loop_(BlockType::Empty);
    f.ins().local_get(i).local_get(len).i32_ge_u();
    f.br_if(done);
    f.ins()
        .local_get(array)
        .local_get(i)
        .local_get(address)
        .local_get(i)
        .i32_add()
        .i32_load8_u(MemArg {
            offset: 0,
            align: 0,
            target: MemArgTarget::Memory(0),
            ordering: None,
        })
        .array_set(ty)
        .local_get(i)
        .i32_const(1)
        .i32_add()
        .local_set(i);
    f.br(again);
    f.end();
    f.end();
    f.ins().local_get(array).ref_as_non_null();
    for local in [address, len, array, i] {
        f.free(local);
    }
}

/// Defines the function that tells whether a uniform value has one of
/// `structs`.
fn add_is_one_of(m: &mut ModuleState, structs: impl Iterator<Item = TypeIdx>) -> FuncIdx {
    let ty = m.func_type(&[UNIFORM], &[ValType::I32]);
    let mut f = FuncState::new(1);
    let value = f.param(0);
    for ty in structs {
        f.ins().local_get(value).ref_test(ty.heap_type());
        f.if_(BlockType::Empty);
        f.ins().i32_const(1).return_();
        f.end();
    }
    f.ins().i32_const(0);
    m.add_func(ty, f.finish())
}
