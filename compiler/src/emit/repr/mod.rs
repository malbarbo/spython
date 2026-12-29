//! How each value is laid out in wasm. No other module knows it.

mod array;
mod dynamic;
mod float;
mod int;
mod integer;
mod object;
pub(super) mod str;
mod uniform;

use std::collections::{BTreeSet, HashMap};

use wasm_encoder::{BlockType, ConstExpr, HeapType, MemArg, MemArgTarget, StorageType, ValType};

use super::dispatch;
use super::layout::{Counts, HeaderField, Layout};
use super::module::{
    Composite, FuncIdx, FuncState, GlobalIdx, Ins, Label, LocalIdx, ModuleState, TypeIdx,
};
use super::runtime::exc::{Exceptions, Raisable, SystemExit, Try};
use super::runtime::host::{Capture, Host};
use crate::cpython::{Class, MATH_DOMAIN_ERROR, MEMORY_ERROR, Message, STR_INDEX_OUT_OF_RANGE};
use crate::ir::{
    ArithOp, ArrayId, ArrayType, BitOp, Capture as CaptureOf, Case, Choice, ClassId, CmpOp,
    CodePointSet, DivOp, FieldId, FloatFunc2, FloatOp, FuncId, FuncType, FuncTypeId, Identity,
    IntegerOp, Literal, MEMBER_VALUE, MathFunc, MathFunc2, Raising, Rep, SiteFrame, UserClass,
    ValueKind,
};
use array::ArrayRepr;
use dynamic::{add_is_one_of, get_field};
use float::FloatRepr;
use int::{IntRepr, compare_i32};
use object::FieldPlace;
pub(super) use object::{Absence, absence};
use str::StrRepr;
pub(super) use uniform::UNIFORM;
use uniform::UniformRepr;

/// The `hash` of `None`, a constant since CPython 3.12.
const NONE_HASH: i64 = 4238894112;

/// A function on uniform values that the module gets at its first use.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Helper {
    /// `(func (param (ref null eq)))`, which writes a value of a union.
    Write,
    /// `(func (param (ref null eq) (ref null eq)) (result i32))`, which
    /// compares two values of a union, as [`Reprs::add_uniform_compare`]
    /// says.
    Compare,
    /// `(func (param (ref null eq)) (result (ref $Str)))`, which gives the
    /// `repr` of a value of a union.
    Repr,
    /// `(func (param (ref null eq)) (result (ref $Str)))`, which gives the
    /// `str` of a value of a union.
    Str,
    /// `(func (param (ref null eq)) (result i32))`, which gives the truth
    /// of a value of a union, true for an object.
    Truth,
    /// `(func (param (ref null eq)) (result i64))`, which gives the `hash`
    /// of `None`, a number, a `str` or a function of a union.
    Hash,
    /// `(func (param (ref null eq)) (result i32))`, which tells whether
    /// the `repr` of an object runs.
    InRepr,
    /// `(func (param (ref null eq)) (result i32))`, which tells whether a
    /// value is a bound method.
    IsBound,
    /// The same for a [`ValueKind::BuiltinMethod`] alone.
    IsBuiltinMethod,
    /// `(func (param (ref null eq)) (result (ref null eq)))`, which gives
    /// the object of a bound method.
    BoundObject,
    /// `(func (param (ref null eq) (ref null eq)) (result i32))`, which
    /// tells whether two functions are equal, as [`Reprs::add_func_eq`]
    /// says.
    FuncEq,
    /// `(func (param (ref null eq)) (result (ref null eq)))`, which gives
    /// the function that a chain of adapters calls, as
    /// [`Reprs::add_unwrap`] says.
    Unwrap,
    /// `(func (param (ref null eq)) (result (ref null eq)))`, which gives
    /// the `int` that a value is, as [`Reprs::add_integer`] says.
    Integer,
}

pub(crate) struct Reprs {
    int: IntRepr,
    float: FloatRepr,
    str: StrRepr,
    uniform: UniformRepr,
    array: ArrayRepr,
    /// The function of each operator on two `int`s of the program, as
    /// [`integer::add_arith`] gives it.
    integer_ops: HashMap<IntegerOp, FuncIdx>,
    /// The functions of [`Helper`] that the module has.
    helpers: HashMap<Helper, FuncIdx>,
    /// The function of [`Self::uniform_eq`] for each list of dataclasses
    /// and their functions.
    uniform_eqs: HashMap<Vec<(ClassId, FuncIdx)>, FuncIdx>,
    /// `(func (param (ref null $Obj)) (result i32))`, which gives the
    /// identity of an object, by the root of the classes whose objects it
    /// takes, or `None` when it takes every object.
    identities: HashMap<Option<ClassId>, FuncIdx>,
    /// The global of the last identity given, which the functions of
    /// `identities` share.
    identity_last: Option<GlobalIdx>,
    /// The struct of the value of each bound method, of either kind, with
    /// the field of the object. The number of the name of the method is in
    /// the next one.
    bound: Vec<(TypeIdx, u32)>,
    /// The ones of [`Self::bound`] of a [`ValueKind::BuiltinMethod`].
    builtin_methods: Vec<(TypeIdx, u32)>,
    /// The struct of each adapter, with the field of the function that it
    /// calls.
    adapters: Vec<(TypeIdx, u32)>,
    exc: Exceptions,
    layout: Layout,
    /// The places of the struct of each class after the header.
    places: Vec<Vec<FieldPlace>>,
    /// The global of each member of each class, which `_start` fills.
    members: Vec<Vec<GlobalIdx>>,
    /// The functions of the program that the module calls, once
    /// [`Self::link`] takes them.
    funcs: Option<LinkedFuncs>,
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
    /// The class of the `int`s that do not fit in 31 bits, when the program
    /// may make one.
    big_int: Option<ClassId>,
    /// Whether the value of a function has a field for its identity.
    func_identity: bool,
    /// The type without defaults of each type of function.
    func_roots: Vec<usize>,
    /// The type of the field of each default of each type of function,
    /// from the last parameter to the first.
    func_defaults: Vec<Vec<ValType>>,
}

/// The functions of the program that the module calls for a value whose
/// type it finds when it runs.
pub(crate) struct LinkedFuncs {
    /// The function that gives the `str` of an object of each class, when
    /// the program writes one.
    pub class_str: Vec<Option<FuncIdx>>,
    /// The function that gives the `repr` of an object of each class, and
    /// the one that gives the `repr` of a `str`, when the program gives the
    /// `repr` of a value of a union.
    pub class_repr: Vec<Option<FuncIdx>>,
    pub str_repr: Option<FuncIdx>,
    /// As [`Program::func_repr`](crate::ir::Program::func_repr).
    pub func_repr: Option<FuncIdx>,
    /// The `__eq__` of each copy of a generic class of the prelude, which
    /// takes the object and a uniform value.
    pub copy_eqs: Vec<(ClassId, FuncIdx)>,
    /// The function that tells whether a tuple of each class of a tuple is
    /// equal to a uniform value.
    pub tuple_eqs: Vec<(ClassId, FuncIdx)>,
    /// [`BigInt::compare`](crate::ir::BigInt::compare), when the program may
    /// make a large `int`.
    pub big_compare: Option<FuncIdx>,
}

/// The place in `funcs` of the type of a function of `funcs` with another
/// number of defaults.
fn with_defaults(funcs: &[FuncType]) -> impl Fn(&FuncType, usize) -> usize {
    let ids: HashMap<(&[Rep], Rep, usize), usize> = (funcs.iter().enumerate())
        .map(|(i, func)| ((&func.params[..], func.ret, func.defaults), i))
        .collect();
    move |func, defaults| {
        *ids.get(&(&func.params[..], func.ret, defaults))
            .expect("a type of function with fewer defaults")
    }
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
    /// The class of the `int`s that do not fit in 31 bits.
    pub big_int: Option<ClassId>,
    /// The objects that have a field for their identity.
    pub identity: &'p Identity,
    /// Whether the value of a function has a field for its identity.
    pub func_identity: bool,
    /// `Raisable`, the root of every exception.
    pub raisable: ClassId,
    /// Whether the program sets the cause of an exception.
    pub chained: bool,
}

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
            big_int,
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
            &Counts {
                arrays: arrays.len(),
                funcs: funcs.len(),
                closures: closures.len(),
                cells: cells.len(),
            },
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
            integer_ops: HashMap::new(),
            helpers: HashMap::new(),
            identities: HashMap::new(),
            identity_last: None,
            uniform_eqs: HashMap::new(),
            bound: Vec::new(),
            builtin_methods: Vec::new(),
            adapters: Vec::new(),
            exc,
            layout,
            members: Vec::new(),
            places: Vec::new(),
            funcs: None,
            array_items: arrays.iter().map(|array| array.item).collect(),
            repr_stack: None,
            cells: cells.to_vec(),
            int_member,
            big_int,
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
        let places: Vec<Vec<FieldPlace>> = (classes.iter().zip(0..))
            .map(|(class, i)| {
                let id = ClassId::new(i);
                (class.fields.iter().enumerate())
                    .flat_map(|(field, declared)| {
                        let field = FieldId::new(field);
                        let value =
                            (reprs.layout.slot(id, field)).map(|_| field_type(class, declared.rep));
                        let flag = reprs.layout.flag(id, field).map(|_| ValType::I32);
                        (value.into_iter().chain(flag)).map(|ty| FieldPlace { ty, absent: None })
                    })
                    .collect()
            })
            .collect();
        reprs.places = places;
        let of_kind = |kind| {
            (closures.iter().enumerate())
                .filter(move |(_, (_, _, other))| *other == kind)
                .map(|(i, (ty, _, _))| (i, *ty))
        };
        let with_defaults = with_defaults(funcs);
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
        reprs.define_types(m, types, &with_defaults);
        if classes.iter().any(|class| class.repr_guard) {
            let node = reprs.layout.repr_node();
            let top = m.global(node.ref_to(true), &ConstExpr::ref_null(node.heap_type()));
            reprs.repr_stack = Some((node, top));
        }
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

    /// Defines the types of the program in the rec group that the layout
    /// describes, in its order.
    fn define_types(
        &self,
        m: &mut ModuleState,
        types: &Types,
        with_defaults: &impl Fn(&FuncType, usize) -> usize,
    ) {
        let layout = &self.layout;
        let mut group = m.rec_group();
        group.push(layout.root(), &layout.root_struct(), None, false);
        let structs: Vec<Composite> = (types.classes.iter().zip(&self.places).zip(0..))
            .map(|((class, places), i)| {
                let types: Vec<ValType> = places.iter().map(|place| place.ty).collect();
                layout.class_struct(ClassId::new(i), &types, class.mutable)
            })
            .collect();
        for &class in layout.order() {
            let base = (layout.base(class)).map_or(layout.root(), |base| layout.class(base));
            let fields = structs.get(class.index()).expect("a class");
            group.push(
                layout.class(class),
                fields,
                Some(base),
                !layout.is_open(class),
            );
        }
        for (i, fields) in structs.iter().enumerate() {
            let class = ClassId::new(i);
            if layout.is_open(class) {
                group.push(layout.exact(class), fields, Some(layout.class(class)), true);
            }
        }
        for (i, array) in types.arrays.iter().enumerate() {
            let item = self.local_type(array.item).expect("an item has a value");
            group.push(layout.array(i), &ArrayRepr::composite(item), None, true);
        }
        // The struct of a value of a type of function is open, for the
        // values whose code captures variables and for the values of the
        // type with one more default, which add its field.
        for (i, func) in types.funcs.iter().enumerate() {
            let (value, code) = layout.func(i);
            let params = std::iter::once(value.ref_to(true))
                .chain(
                    (func.params.iter())
                        .map(|rep| self.local_type(*rep).expect("a parameter has a value")),
                )
                .collect();
            let results = self.value_type(func.ret).into_iter().collect();
            let fields = self.value_fields(FuncTypeId::new(i));
            let base = (func.defaults.checked_sub(1))
                .map(|fewer| layout.func(with_defaults(func, fewer)).0);
            group.push(value, &Composite::Struct(fields), base, false);
            group.push(code, &Composite::Func(params, results), None, true);
        }
        for (i, (ty, captures, _)) in types.closures.iter().enumerate() {
            let (value, _) = layout.func(ty.index());
            let captures = captures.iter().map(|capture| {
                let ty = if capture.cell {
                    self.cell_type(capture.rep).ref_to(true)
                } else {
                    (self.local_type(capture.rep)).expect("a capture has a value")
                };
                (StorageType::Val(ty), false)
            });
            let fields = (self.value_fields(*ty).into_iter())
                .chain(captures)
                .collect();
            group.push(
                layout.closure(i),
                &Composite::Struct(fields),
                Some(value),
                true,
            );
        }
        // A cell holds its value and whether the variable has one.
        for (i, rep) in types.cells.iter().enumerate() {
            let value = self.local_type(*rep).expect("a cell has a value");
            let fields = vec![
                (StorageType::Val(value), true),
                (StorageType::Val(ValType::I32), true),
            ];
            group.push(layout.cell(i), &Composite::Struct(fields), None, true);
        }
        if types.classes.iter().any(|class| class.repr_guard) {
            let node = layout.repr_node();
            let fields = vec![
                (StorageType::Val(UNIFORM), false),
                (StorageType::Val(node.ref_to(true)), false),
            ];
            group.push(node, &Composite::Struct(fields), None, true);
        }
        m.add_group(group);
    }

    /// Pushes the null, the zero or the empty `str` of the type of `rep`,
    /// and nothing for `None`.
    fn push_zero(&self, ins: &mut Ins, rep: Rep) {
        if let Some(ty) = self.value_type(rep) {
            zero(ins, ty, self.str.type_index());
        }
    }

    /// The functions that [`Self::link`] took.
    fn funcs(&self) -> &LinkedFuncs {
        self.funcs.as_ref().expect("the functions of the program")
    }

    /// The function of `which`, which the module gets at the first use.
    fn helper(&mut self, m: &mut ModuleState, which: Helper) -> FuncIdx {
        if let Some(func) = self.helpers.get(&which) {
            return *func;
        }
        let func = match which {
            Helper::Write => self.add_uniform_write(m),
            Helper::Compare => self.add_uniform_compare(m),
            Helper::Repr => self.add_uniform_repr(m),
            Helper::Str => self.add_uniform_str(m),
            Helper::Truth => self.add_uniform_truth(m),
            Helper::Hash => self.add_uniform_hash(m),
            Helper::InRepr => self.add_in_repr(m),
            Helper::IsBound => add_is_one_of(m, self.bound.iter().map(|(ty, _)| *ty)),
            Helper::IsBuiltinMethod => {
                add_is_one_of(m, self.builtin_methods.iter().map(|(ty, _)| *ty))
            }
            Helper::BoundObject => self.add_bound_object(m),
            Helper::FuncEq => {
                let unwrap = self.helper(m, Helper::Unwrap);
                self.add_func_eq(m, unwrap)
            }
            Helper::Unwrap => self.add_unwrap(m),
            Helper::Integer => self.add_integer(m),
        };
        self.helpers.insert(which, func);
        func
    }

    /// The types of the classes of the program.
    pub fn layout(&self) -> &Layout {
        &self.layout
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
            Rep::Uniform | Rep::Integer => Some(UNIFORM),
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

    /// The type of an `int` on the stack.
    fn int_type(&self) -> ValType {
        self.value_type(Rep::Int).expect("an int has a value")
    }

    /// The type of a value of `rep` on the stack, and `None` for a rep that
    /// has no value. The type of an object takes null, since a local of it
    /// starts as null, but no value of the rep is null.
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
        if rep == Rep::Str {
            self.str_literal(m, f, "");
        } else {
            self.push_zero(&mut f.ins(), rep);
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
            (Rep::Int, Rep::Uniform | Rep::Integer) => {
                self.int.as_i32(f);
                self.uniform.box_int(&mut f.ins());
            }
            // An `int` of any size is in the form of a uniform value.
            (Rep::Integer, Rep::Uniform) => {}
            (Rep::Object(class), Rep::Integer) if self.big_int == Some(class) => {}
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
            // The two have one type, so nothing tests for a null here.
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
                    self.field(f, class, MEMBER_VALUE, Rep::Int);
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
            // An `int` that does not fit in 31 bits stops the program.
            (Rep::Integer, Rep::Int) => {
                let i31 = self.uniform.box_type(m, Rep::Int);
                f.ins().ref_cast(i31, false).i31_get_s();
                self.int.small_as_int(f);
            }
            (Rep::Uniform, Rep::Integer) => {
                let func = self.helper(m, Helper::Integer);
                f.ins().call(func);
            }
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
            (Rep::Uniform, Rep::Int | Rep::Integer | Rep::Float | Rep::Bool) => {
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
            (Rep::Uniform, Rep::Int | Rep::Integer) => {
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
            | Rep::Integer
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

    /// Raises the exception of `message`.
    pub fn raise(&mut self, m: &mut ModuleState, f: &mut FuncState, message: &Message) {
        self.exc.raise(m, &mut self.str, f, message);
    }

    /// Takes `funcs`, and defines the functions that read the struct of an
    /// exception, with the classes and the functions of `exceptions.py` that
    /// `raising` names. `index` gives the index of a function of the program.
    pub fn link(
        &mut self,
        m: &mut ModuleState,
        host: &Host,
        funcs: LinkedFuncs,
        raising: &Raising,
        index: impl Fn(FuncId) -> FuncIdx,
    ) {
        self.funcs = Some(funcs);
        let place = |field| self.layout.header_place(Some(raising.root), field);
        let raisable = Raisable {
            ty: self.layout.class(raising.root),
            traceback: place(HeaderField::Traceback),
            context: place(HeaderField::Context),
            hint: place(HeaderField::Hint),
            cause: (self.layout.is_chained())
                .then(|| (place(HeaderField::Cause), place(HeaderField::Suppress))),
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
    pub fn raise_object(&self, f: &mut FuncState) {
        self.exc.raise_object(f);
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
            Rep::Uniform | Rep::Integer => {
                let func = self.helper(m, Helper::Truth);
                f.ins().call(func);
            }
            // A function is true.
            Rep::Object(_) | Rep::ObjectOrNone(_) | Rep::Func(_) => {
                f.ins().ref_is_null().i32_eqz();
            }
            Rep::I64 | Rep::I32 | Rep::Array(_) => unreachable!("the truth of {rep:?}"),
        }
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
            | Rep::Integer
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

    /// Pops two `int`s of the program and pushes the result of `op`, where
    /// `slow` is the function of `big.py` for any two of them.
    pub fn integer_arith(
        &mut self,
        m: &mut ModuleState,
        f: &mut FuncState,
        op: IntegerOp,
        slow: FuncIdx,
    ) {
        let func = *(self.integer_ops.entry(op)).or_insert_with(|| integer::add_arith(m, op, slow));
        f.ins().call(func);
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
        // This takes that an `int` is an `i32`: the index is under the code
        // point, so a conversion of it would need a local.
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
        // This takes that an `int` is an `i32`: the mode is under the
        // number, so a conversion of it would need a local.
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
                let func = self.helper(m, Helper::Hash);
                f.ins().call(func);
            }
            _ => unreachable!("the hash of {rep:?}"),
        }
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
            get_field(f, value, bound, first);
            self.identity(m, f, Rep::Uniform);
            self.int.as_i32(f);
            f.ins().i64_extend_i32_s().i64_const(31).i64_mul();
            get_field(f, value, bound, first + 1);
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

    /// Pops a `str`, an `int` `start` and a `stop`, and pushes the slice of
    /// the `str` between the two.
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
                let compare = self.helper(m, Helper::Compare);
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
                f.ins().i32_const(0);
                compare_i32(&mut f.ins(), op);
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
                let eq = self.helper(m, Helper::FuncEq);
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
            Rep::Integer | Rep::None | Rep::StrOrNone | Rep::Array(_) | Rep::I64 | Rep::I32 => {
                unreachable!("a comparison of {rep:?}")
            }
        }
    }

    /// Pops a value of `rep` and writes what `str` gives for it to the
    /// standard output, as one call of `write` in CPython. `None` has no
    /// value to pop.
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
            Rep::Uniform | Rep::Integer => {
                let write = self.helper(m, Helper::Write);
                f.ins().call(write);
            }
            Rep::None => {
                self.str.literal(m, f, "None");
                self.str.write(f);
            }
            Rep::Object(class) => {
                f.ins().call(self.class_str(class));
                self.str.write(f);
            }
            Rep::ObjectOrNone(class) => {
                let value = f.temp(self.class(class).ref_to(true));
                f.ins().local_tee(value).ref_is_null();
                f.if_(BlockType::Empty);
                self.write(m, f, Rep::None);
                f.else_();
                f.ins().local_get(value);
                self.write(m, f, Rep::Object(class));
                f.end();
                f.free(value);
            }
            Rep::I64 | Rep::I32 | Rep::Array(_) => unreachable!("the prelude writes no {rep:?}"),
            Rep::Func(_) => unreachable!("a write of a function"),
        }
    }

    /// The function that gives the `str` of an object of `class`.
    fn class_str(&self, class: ClassId) -> FuncIdx {
        self.funcs()
            .class_str
            .get(class.index())
            .copied()
            .flatten()
            .expect("the str of a class whose objects the program writes")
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
