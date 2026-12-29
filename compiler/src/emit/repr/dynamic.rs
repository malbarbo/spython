//! The operations on a uniform value, which test its type when they run.

use wasm_encoder::{BlockType, ValType};

use super::int::compare_i32;
use super::uniform::{BOXED, I31};
use super::{Helper, NONE_HASH, Reprs, UNIFORM};
use crate::cpython::Class;
use crate::emit::dispatch;
use crate::emit::module::{FuncIdx, FuncState, LocalIdx, ModuleState, TypeIdx};
use crate::ir::{ClassId, CmpOp, FUNCTION_REPR, FuncTypeId, MEMBER_VALUE, Rep};

impl Reprs {
    /// Pops a value of a union and pushes its `repr`, which may raise.
    pub fn uniform_repr(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        let func = self.helper(m, Helper::Repr);
        f.ins().call(func);
    }

    /// Pops a value of a union and pushes its `str`, which may raise.
    pub fn uniform_str(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        let func = self.helper(m, Helper::Str);
        f.ins().call(func);
    }

    /// Defines the function that gives the `str` of a value of a union,
    /// after the test of its type.
    pub(super) fn add_uniform_str(&mut self, m: &mut ModuleState) -> FuncIdx {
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
    pub(super) fn add_uniform_repr(&mut self, m: &mut ModuleState) -> FuncIdx {
        let results = [self.str.val_type(false)];
        let classes = (0..self.layout.classes()).map(ClassId::new).collect();
        self.add_uniform_dispatch(m, &results, classes, |reprs, m, f, rep| match rep {
            Rep::None => reprs.str.literal(m, f, "None"),
            Rep::Str => {
                f.ins()
                    .call(reprs.funcs().str_repr.expect("the repr of a str"));
            }
            Rep::Object(class) => match (reprs.funcs().class_repr.get(class.index()))
                .copied()
                .flatten()
            {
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
        // A member of an `IntEnum` is an object here, with the `str` of its
        // class, so the test of an `int` is only the one of its box.
        let boxes = BOXED.map(|rep| (rep, self.uniform.box_type(m, rep)));
        for (rep, ty) in boxes.into_iter().chain([(Rep::Str, str)]) {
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
        if let Some(repr) = self.funcs().func_repr {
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

    /// Pushes the `bool` of whether the uniform value in `value` is a value
    /// of `rep`, an `int`, a `float` or a `bool`. A member of an `IntEnum`
    /// is the `int` of its value, and a `bool` is none. Only `Rep::Integer`
    /// finds an `int` that does not fit in 31 bits.
    pub(super) fn test_box(
        &mut self,
        m: &mut ModuleState,
        f: &mut FuncState,
        value: LocalIdx,
        rep: Rep,
    ) {
        let boxed = match rep {
            Rep::Integer => Rep::Int,
            rep => rep,
        };
        let ty = self.uniform.box_type(m, boxed);
        f.ins().local_get(value).ref_test(ty);
        if let Some(class) = self.int_member
            && boxed == Rep::Int
        {
            f.ins().local_get(value);
            self.is_int_member(f, class);
            if rep == Rep::Int && self.big_int.is_some() {
                f.if_(BlockType::Result(ValType::I32));
                self.member_value(f, value, class);
                f.ins().ref_test(ty);
                f.else_();
                f.ins().i32_const(0);
                f.end();
            }
            f.ins().i32_or();
        }
        if rep == Rep::Integer
            && let Some(class) = self.big_int
        {
            f.ins().local_get(value);
            dispatch::test_class(f, &self.layout, class, Rep::Uniform, false);
            f.ins().i32_or();
        }
    }

    /// Defines the function that gives the `int` that a uniform value is: 0
    /// or 1 for a `bool`, the value of a member of an `IntEnum`, and any
    /// other `int` as it is. A value that is no `int` stops the program.
    pub(super) fn add_integer(&mut self, m: &mut ModuleState) -> FuncIdx {
        let ty = m.func_type(&[UNIFORM], &[UNIFORM]);
        let mut f = FuncState::new(1);
        let value = f.param(0);
        if let Some(class) = self.big_int {
            f.ins().local_get(value);
            dispatch::test_class(&mut f, &self.layout, class, Rep::Uniform, false);
            f.if_(BlockType::Empty);
            f.ins().local_get(value).return_();
            f.end();
            if let Some(class) = self.int_member {
                f.ins().local_get(value);
                self.is_int_member(&mut f, class);
                f.if_(BlockType::Empty);
                self.member_value(&mut f, value, class);
                f.ins().return_();
                f.end();
            }
        }
        f.ins().local_get(value);
        self.narrow(m, &mut f, Rep::Uniform, Rep::Int);
        self.widen(m, &mut f, Rep::Int, Rep::Integer);
        m.add_func(ty, f.finish())
    }

    /// Pushes the value of the member of `class`, the base of each
    /// `IntEnum`, in `value`.
    pub(super) fn member_value(&self, f: &mut FuncState, value: LocalIdx, class: ClassId) {
        f.ins().local_get(value);
        dispatch::cast_class(f, &self.layout, class);
        self.field(f, class, MEMBER_VALUE, Rep::Integer);
    }

    /// Pops a uniform value and pushes the `bool` of whether it is an `int`
    /// that does not fit in 31 bits, an object of `class` or a member of an
    /// `IntEnum` with such a value.
    pub(super) fn is_big_int(&mut self, m: &mut ModuleState, f: &mut FuncState, class: ClassId) {
        if self.int_member.is_some() {
            let func = self.helper(m, Helper::IsBig);
            f.ins().call(func);
        } else {
            dispatch::test_class(f, &self.layout, class, Rep::Uniform, false);
        }
    }

    /// Defines the function of [`Self::is_big_int`] for a program with an
    /// `IntEnum`.
    pub(super) fn add_is_big(&mut self, m: &mut ModuleState) -> FuncIdx {
        let ty = m.func_type(&[UNIFORM], &[ValType::I32]);
        let mut f = FuncState::new(1);
        let value = f.param(0);
        let big = self.big_int.expect("the class of the large ints");
        let member = self.int_member.expect("the base of the members");
        f.ins().local_get(value);
        self.is_int_member(&mut f, member);
        f.if_(BlockType::Empty);
        self.member_value(&mut f, value, member);
        f.ins().local_set(value);
        f.end();
        f.ins().local_get(value);
        dispatch::test_class(&mut f, &self.layout, big, Rep::Uniform, false);
        m.add_func(ty, f.finish())
    }

    /// Pops a function and pushes the `bool` of whether it is a bound
    /// method, or an adapter that calls one.
    pub fn is_bound(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        self.unwrap(m, f);
        let func = self.helper(m, Helper::IsBound);
        f.ins().call(func);
    }

    /// Pops a function and pushes the `bool` of whether it is a
    /// [`crate::ir::ValueKind::BuiltinMethod`], or an adapter that calls one.
    pub fn is_builtin_method(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        self.unwrap(m, f);
        let func = self.helper(m, Helper::IsBuiltinMethod);
        f.ins().call(func);
    }

    /// Pops a bound method, or an adapter that calls one, and pushes its
    /// object, as a uniform value.
    pub fn bound_object(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        self.unwrap(m, f);
        let func = self.helper(m, Helper::BoundObject);
        f.ins().call(func);
    }

    /// Defines the function that gives the object of a bound method.
    pub(super) fn add_bound_object(&self, m: &mut ModuleState) -> FuncIdx {
        let ty = m.func_type(&[UNIFORM], &[UNIFORM]);
        let mut f = FuncState::new(1);
        let value = f.param(0);
        for (bound, field) in &self.bound {
            f.ins().local_get(value).ref_test(bound.heap_type());
            f.if_(BlockType::Empty);
            get_field(&mut f, value, *bound, *field);
            f.ins().return_();
            f.end();
        }
        f.ins().unreachable();
        m.add_func(ty, f.finish())
    }

    /// Pops a uniform value and pushes the function that it calls when it
    /// is an adapter, or the value itself otherwise.
    pub fn unwrap(&mut self, m: &mut ModuleState, f: &mut FuncState) {
        if self.adapters.is_empty() {
            return;
        }
        let func = self.helper(m, Helper::Unwrap);
        f.ins().call(func);
    }

    /// Defines the function that gives the function that an adapter calls,
    /// through any number of adapters, and any other value as it is.
    pub(super) fn add_unwrap(&self, m: &mut ModuleState) -> FuncIdx {
        let ty = m.func_type(&[UNIFORM], &[UNIFORM]);
        let mut f = FuncState::new(1);
        let value = f.param(0);
        let unwrap = f.loop_(BlockType::Empty);
        for (adapter, field) in &self.adapters {
            f.ins().local_get(value).ref_test(adapter.heap_type());
            f.if_(BlockType::Empty);
            get_field(&mut f, value, *adapter, *field);
            f.ins().local_set(value);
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
    pub(super) fn add_func_eq(&self, m: &mut ModuleState, unwrap: FuncIdx) -> FuncIdx {
        let ty = m.func_type(&[UNIFORM, UNIFORM], &[ValType::I32]);
        let mut f = FuncState::new(2);
        let (a, b) = (f.param(0), f.param(1));
        for value in [a, b] {
            f.ins().local_get(value).call(unwrap).local_set(value);
        }
        let mut parts = Vec::new();
        for (value, other) in [(a, b), (b, a)] {
            let (object, name) = (f.local(UNIFORM), f.local(ValType::I32));
            let found = f.block(BlockType::Empty);
            for &(bound, first) in &self.bound {
                f.ins().local_get(value).ref_test(bound.heap_type());
                f.if_(BlockType::Empty);
                for (field, local) in [(first, object), (first + 1, name)] {
                    get_field(&mut f, value, bound, field);
                    if local == name {
                        self.int.as_i32(&mut f);
                    }
                    f.ins().local_set(local);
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

    /// Defines the function that gives the truth of a value of a union,
    /// after the test of its type.
    pub(super) fn add_uniform_truth(&mut self, m: &mut ModuleState) -> FuncIdx {
        let ty = m.func_type(&[UNIFORM], &[ValType::I32]);
        let mut f = FuncState::new(1);
        let value = f.param(0);
        f.ins().local_get(value).ref_is_null();
        f.if_(BlockType::Empty);
        f.ins().i32_const(0).return_();
        f.end();
        self.return_scalar(m, &mut f, value, Self::truth);
        f.ins().i32_const(1);
        m.add_func(ty, f.finish())
    }

    /// Returns what `on` gives for the uniform value in `value` when it is
    /// a number, a `bool` or a `str`, and goes on otherwise. `on` finds the
    /// value on the stack in the form of its rep.
    fn return_scalar(
        &mut self,
        m: &mut ModuleState,
        f: &mut FuncState,
        value: LocalIdx,
        on: fn(&mut Self, &mut ModuleState, &mut FuncState, Rep),
    ) {
        for rep in BOXED.into_iter().chain([Rep::Str]) {
            if rep == Rep::Str {
                let str = self.str.type_index().heap_type();
                f.ins().local_get(value).ref_test(str);
            } else {
                self.test_box(m, f, value, rep);
            }
            f.if_(BlockType::Empty);
            f.ins().local_get(value);
            self.narrow(m, f, Rep::Uniform, rep);
            on(self, m, f, rep);
            f.ins().return_();
            f.end();
        }
    }

    /// Defines the function that gives the `hash` of a value of a union
    /// that is `None`, a number, a `str` or a function. The lowering tests
    /// the classes of an object before it.
    pub(super) fn add_uniform_hash(&mut self, m: &mut ModuleState) -> FuncIdx {
        let ty = m.func_type(&[UNIFORM], &[ValType::I64]);
        let mut f = FuncState::new(1);
        let value = f.param(0);
        f.ins().local_get(value).ref_is_null();
        f.if_(BlockType::Empty);
        f.ins().i64_const(NONE_HASH).return_();
        f.end();
        self.return_scalar(m, &mut f, value, Self::hash);
        if self.func_identity {
            self.hash_func(m, &mut f, value);
        }
        f.ins().unreachable();
        m.add_func(ty, f.finish())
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
        let ty = m.func_type(&[UNIFORM, UNIFORM], &[ValType::I32]);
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
        let compare = self.helper(m, Helper::Compare);
        f.ins().local_get(a).local_get(b).call(compare).i32_eqz();
        m.add_func(ty, f.finish())
    }

    /// Defines the function that compares two values of a union. It gives
    /// -1, 0 or 1 as the first value comes before, with or after the
    /// second, and 2 when they have no order. An `int` that does not fit in
    /// 31 bits goes to the function of `big.py`. Two other numbers compare as
    /// `float`s, which is exact for an `int` of 31 bits, and a NaN has no
    /// order. Two `str`s compare by their code points. `None` is equal to
    /// `None` alone, and a number and a `str` have no order. Two objects of
    /// a copy, and a tuple and any value, go to the functions of
    /// [`super::LinkedFuncs`], and two functions to the one of
    /// [`Self::add_func_eq`], which find whether they are equal. Any other
    /// object is equal to itself alone. The checker rejects an order
    /// between values without one, so only `==` and `!=` see a 2 that is
    /// not a NaN.
    pub(super) fn add_uniform_compare(&mut self, m: &mut ModuleState) -> FuncIdx {
        let ty = m.func_type(&[UNIFORM, UNIFORM], &[ValType::I32]);
        let mut f = FuncState::new(2);
        let (a, b) = (f.param(0), f.param(1));
        let unordered = 2;
        // Two `int`s of 31 bits, the most common values, need no other test.
        f.ins().local_get(a).ref_test(I31);
        f.ins().local_get(b).ref_test(I31).i32_and();
        f.if_(BlockType::Empty);
        for op in [CmpOp::Gt, CmpOp::Lt] {
            for value in [a, b] {
                f.ins().local_get(value).ref_cast(I31, false).i31_get_s();
            }
            compare_i32(&mut f.ins(), op);
        }
        f.ins().i32_sub().return_();
        f.end();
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
        if let (Some(class), Some(compare)) = (self.big_int, self.funcs().big_compare) {
            for value in [a, b] {
                f.ins().local_get(value);
                self.is_big_int(m, &mut f, class);
            }
            f.ins().i32_or();
            f.if_(BlockType::Empty);
            f.ins().local_get(a).local_get(b).call(compare);
            self.int.as_i32(&mut f);
            f.ins().return_();
            f.end();
        }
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
        let classes: Vec<ClassId> = self
            .funcs()
            .copy_eqs
            .iter()
            .map(|(class, _)| *class)
            .collect();
        let id = self.uniform_id(&mut f, a);
        self.same_class(&mut f, (id, b), &classes, &mut |f, i| {
            let (class, eq) = *self.funcs().copy_eqs.get(i).expect("a class of an arm");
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
        let ids = (self.layout).ids_of(self.funcs().tuple_eqs.iter().map(|(class, _)| *class));
        dispatch::by_id(&mut f, &ids, false, &mut |f, i| {
            let (class, eq) = *self.funcs().tuple_eqs.get(i).expect("a class of an arm");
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
        for value in [a, b] {
            for (i, rep) in BOXED.into_iter().enumerate() {
                self.test_box(m, &mut f, value, rep);
                if i > 0 {
                    f.ins().i32_or();
                }
            }
        }
        f.ins().i32_and().i32_eqz();
        f.if_(BlockType::Empty);
        let eq = self.helper(m, Helper::FuncEq);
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
        for rep in BOXED.into_iter().filter(|rep| *rep != Rep::Float) {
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
    pub(super) fn add_uniform_write(&mut self, m: &mut ModuleState) -> FuncIdx {
        let classes = self.str_classes();
        self.add_uniform_dispatch(m, &[], classes, |reprs, m, f, rep| reprs.write(m, f, rep))
    }

    /// The classes with a function for the `str` of their objects. The
    /// `print` and the `str` of a union make it for each class in the type
    /// of the union.
    fn str_classes(&self) -> Vec<ClassId> {
        (0..self.layout.classes())
            .filter(|&i| self.funcs().class_str.get(i).copied().flatten().is_some())
            .map(ClassId::new)
            .collect()
    }
}

/// Pushes the field `field` of `value`, a uniform value that is a struct of
/// the type `ty`.
pub(super) fn get_field(f: &mut FuncState, value: LocalIdx, ty: TypeIdx, field: u32) {
    f.ins()
        .local_get(value)
        .ref_cast(ty.heap_type(), false)
        .struct_get(ty, field);
}

/// Defines the function that tells whether a uniform value has one of
/// `structs`.
pub(super) fn add_is_one_of(
    m: &mut ModuleState,
    structs: impl Iterator<Item = TypeIdx>,
) -> FuncIdx {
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
