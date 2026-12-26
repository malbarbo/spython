//! The functions of the prelude, which the lowering takes from the Python
//! of the package of the prelude when a call reaches them.

use super::shapes::{
    ClassId as CheckerClass, DefId, Shape, call_bindings, expr_shape, function_info,
};
use ruff_db::files::File;
use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};
use ty_module_resolver::{ImportingFile, ModuleName, resolve_module};
use ty_python_semantic::Db;

use std::collections::HashSet;
use std::rc::Rc;

use super::call::{in_place, one_arg, push_arg};
use super::class::{MethodKind, generated_call, if_exact, param, switch};
use super::enums::StrTest;
use super::expr::machine;
use super::special::{class_pairs_body, same_pairs};
use super::{
    Bindings, CopyArgs, Fill, Loaded, Lowering, Op, Param, ParamKind, PreludeParams, Side, Sig,
    TypeArg, Unit, arg_rep, is_enum_def, is_plain, params_of, read, unsupported,
};
use crate::Error;
use crate::cpython::{Class, names};
use crate::ir::{
    ArrayId, Binding, Case, ClassId, CodePointSet, Expr, FuncId, MachineOp, Rep, Site, Stmt, VarId,
    Wasi,
};

/// A method of a list, a `dict`, a `set` or a view of a `dict` whose calls
/// the compiler lowers itself.
#[derive(Clone, Copy)]
enum Special {
    ListExtend,
    DictUpdate,
    FromKeys,
    ViewIsDisjoint,
    SetIterable,
}

/// The modules of the library whose code is in modules of the prelude of
/// their own, which the prelude has only for a program that imports them.
pub(super) const LIBRARIES: [&str; 2] = ["re", "sys"];

/// Each module of the prelude that the database of `file` has, by name. The
/// modules of a library of [`LIBRARIES`] come only when `imported` has it,
/// because a program that does not import it never calls them.
pub(super) fn load<'db>(
    db: &'db dyn Db,
    file: File,
    imported: &[&str],
) -> Vec<(&'static str, Loaded<'db>)> {
    let importing = ImportingFile::ResolverFile(db.program_file(file).resolver_file(db));
    ::prelude::FILES
        .iter()
        .filter_map(|(path, _)| {
            let name = path.strip_suffix(".py")?;
            let library = name.split_once('_').map_or(name, |(library, _)| library);
            if LIBRARIES.contains(&library) && !imported.contains(&library) {
                return None;
            }
            let module = ModuleName::new(&format!("{}.{name}", ::prelude::PACKAGE))?;
            let file = resolve_module(db, importing, &module)?.file(db)?;
            (name != "__init__").then(|| (name, Loaded::new(db, file)))
        })
        .collect()
}

/// The stub of the intrinsics in the database of `file`.
pub(super) fn intrinsics(db: &dyn Db, file: File) -> Option<File> {
    let importing = ImportingFile::ResolverFile(db.program_file(file).resolver_file(db));
    let module = ModuleName::new(&format!("{}.intrinsics", ::prelude::PACKAGE))?;
    resolve_module(db, importing, &module)?.file(db)
}

impl<'a, 'db> Lowering<'a, 'db> {
    /// A call of the function `name` of the module `module` of the prelude,
    /// with one argument for each parameter, in the place of `node`.
    pub(super) fn prelude_call(
        &self,
        node: &impl Ranged,
        module: &str,
        name: &str,
        args: Vec<Expr>,
    ) -> Result<Expr, Error> {
        let func = self
            .prelude_named(module, name)?
            .ok_or_else(|| unsupported(node, "a builtin that the prelude lacks"))?;
        let site = self.call_site(func, node);
        Ok(self.prelude_call_of(func, args, site))
    }

    /// A call of the function `name` of the module `module` of the prelude
    /// at `site`, in code that the lowering adds to the program.
    pub(super) fn prelude_call_at(
        &self,
        module: &str,
        name: &str,
        args: Vec<Expr>,
        site: Site,
    ) -> Result<Expr, Error> {
        let func = self
            .prelude_named(module, name)?
            .expect("a function of the prelude of the compiler");
        Ok(self.prelude_call_of(func, args, Some(site)))
    }

    /// A call of a method of a builtin type, which the prelude defines with
    /// the receiver as the first parameter. A parameter that holds `None`
    /// stands for a parameter of the stub with a default, and a call
    /// without the argument passes `None`.
    pub(super) fn method_call(
        &self,
        call: &ast::ExprCall,
        attr: &ast::ExprAttribute,
    ) -> Result<Expr, Error> {
        if let ast::Expr::Call(sup) = &*attr.value
            && self.builtin_name(&sup.func).as_deref() == Some("super")
        {
            return self.super_call(call, attr, sup);
        }
        // An attribute that holds a class, as a `ClassVar[type[A]]`.
        if let Some((class, exact)) = self.class_value_of(&call.func) {
            return self.class_value_call(call, class, exact);
        }
        let name = attr.attr.as_str();
        // Only a literal template of `str.format` names its fields where
        // the compiler reads them.
        if name == "format" && self.rep_of(expr_shape(self.model(), &*attr.value)) == Some(Rep::Str)
        {
            return match &*attr.value {
                ast::Expr::StringLiteral(template) => self.str_format(call, template),
                _ => Err(unsupported(
                    call,
                    "str.format with a template that is not a literal",
                )),
            };
        }
        // A method through its type, as `float.fromhex(s)` or
        // `str.upper(s)`, takes each argument in the place of a parameter.
        if let ast::Expr::Name(_) = &*attr.value
            && let Some(class) = self.builtin_name(&attr.value)
        {
            if let Some(exception) = self.exception_named(&class) {
                return self.exception_method_call(call, exception, name);
            }
            // The methods of `object` are not the ones of the class of the
            // argument.
            if class == "object" {
                return Err(unsupported(call, "a call of this method"));
            }
            if class == "dict" && name == "fromkeys" {
                return self.dict_fromkeys(call);
            }
            // The method of a class of the prelude, as `list.append(xs, x)`,
            // takes the first argument as its receiver.
            if let [first, rest @ ..] = &*call.arguments.args
                && let Some(rep) = self.rep_of(expr_shape(self.model(), first))
                && let Some(copy) = rep.class()
                && let Some(file) = self.copy_file(copy)
            {
                let receiver = self.expr(first)?;
                if let Some(special) = self.special_method(copy, name) {
                    return self.special_call(call, (special, name), (first, receiver), rest);
                }
                return self.copy_method_call(call, (attr, rest), receiver, (copy, file));
            }
            let unit = builtin_module(&class, name)
                .and_then(|module| self.prelude_unit(module))
                .ok_or_else(|| unsupported(call, "a call of this method"))?;
            return self.bound_call(call, (unit, name), None);
        }
        // A `staticmethod` or a `classmethod` through its class, as
        // `Conta.taxa(x)`, or through `cls`.
        if let Some(class) = self.class_read(&*attr.value)
            && let Some(method) = self.method(class, &attr.attr)
            && !method.kind.takes_self()
        {
            let value = self.class_call(call, (method, class), true)?;
            return self.after(Binding::Class(class), &*attr.value, value);
        }
        // A method through its class, as `Base.__init__(self)`, is the
        // function of the class, with the object as its first argument. A
        // `cls` may hold a class that descends from its class, whose method
        // may differ.
        if let Some(class) = self.class_named(&*attr.value)
            && let Some(method) = self.method(class, &attr.attr)
            && method.kind == MethodKind::Instance
        {
            self.check_not_implemented(call, method)?;
            let value = self.class_call(call, (method, class), true)?;
            return self.after(Binding::Class(class), &*attr.value, value);
        }
        // CPython calls a method of an object through the class of the
        // value, which may not be the class of the object.
        if let Some(found) = self.class_value_of(&attr.value) {
            return self.class_value_method_call(call, attr, found);
        }
        // The class of an `Enum` as a value has the methods of `type`,
        // which the compiler does not have.
        if let Some(Shape::Class(_)) = expr_shape(self.model(), &*attr.value) {
            return Err(unsupported(call, "a call of a method of a class"));
        }
        let mut receiver = self.expr(&attr.value)?;
        // A method of an `IntEnum` or of a `StrEnum` takes the member as an
        // object of the class, and the other methods are those of its `int`
        // or `str`.
        if let Some(class) =
            expr_shape(self.model(), &*attr.value).and_then(|shape| self.primitive_enum_of(&shape))
            && self.method(class, name).is_some()
        {
            let site = self.site(attr.value.range());
            receiver = self.member_object(receiver, class, site);
        }
        self.method_call_on(call, attr, receiver)
    }

    /// `call`, a call of the method `name` through `class`, a builtin class
    /// of exceptions, as `Exception.__str__(e)`, which runs the method of
    /// `class` and not the one of the class of the object.
    fn exception_method_call(
        &self,
        call: &ast::ExprCall,
        class: ClassId,
        name: &str,
    ) -> Result<Expr, Error> {
        // The `__init__` of the prelude takes the tuple of the arguments.
        let method = (self.method(class, name))
            .filter(|method| method.kind == MethodKind::Instance && name != "__init__")
            .ok_or_else(|| unsupported(call, "a call of this method"))?;
        self.check_not_implemented(call, method)?;
        self.class_call(call, (method, class), false)
    }

    /// The method `name` of `class` when the compiler lowers its calls
    /// itself, and `None` otherwise.
    fn special_method(&self, class: ClassId, name: &str) -> Option<Special> {
        let dict = self.is_copy(class, "dict", "Dict");
        match name {
            "extend" if self.is_copy(class, "list", "List") => Some(Special::ListExtend),
            "update" if dict => Some(Special::DictUpdate),
            "fromkeys" if dict => Some(Special::FromKeys),
            "isdisjoint" if self.is_set_view(class) => Some(Special::ViewIsDisjoint),
            _ if self.is_set_iterable_method(class, name) => Some(Special::SetIterable),
            _ => None,
        }
    }

    /// The call `call` of the method `name`, which `special_method` gives
    /// as `special`, on `receiver`, the value of `node`, with `args`.
    fn special_call(
        &self,
        call: &ast::ExprCall,
        (special, name): (Special, &str),
        (node, receiver): (&ast::Expr, Expr),
        args: &[ast::Expr],
    ) -> Result<Expr, Error> {
        match special {
            Special::ListExtend => self.list_extend(call, (node, receiver), args),
            Special::DictUpdate => self.dict_update(call, receiver, args),
            // `fromkeys` of a `dict` makes a new `dict` of the type of the
            // call.
            Special::FromKeys => {
                let dict = self.dict_fromkeys(call)?;
                Ok(Expr::block(vec![Stmt::Expr(receiver)], dict))
            }
            Special::ViewIsDisjoint => self.view_isdisjoint(call, (node, receiver), args),
            Special::SetIterable => self.set_iterable_method(call, name, receiver, args),
        }
    }

    /// The call `call` of the method `attr` on `receiver`, the value of
    /// `attr.value`. A member of an `Enum` in an `int` or in a `str`, or a
    /// `NamedTuple` in a tuple, runs the method of its class.
    pub(super) fn method_call_on(
        &self,
        call: &ast::ExprCall,
        attr: &ast::ExprAttribute,
        receiver: Expr,
    ) -> Result<Expr, Error> {
        let mut own = self.enums_with(&receiver, attr);
        own.extend(self.named_tuples_with(&receiver, attr));
        if own.is_empty() {
            return self.plain_method_call(call, attr, receiver);
        }
        let args = arg_values(call);
        let site = self.site(attr.range());
        self.hold_after(receiver, &args, |receiver, held| {
            self.by_own_class(
                (receiver, own),
                (attr, site),
                &|receiver| {
                    self.substituting(call, held, || self.plain_method_call(call, attr, receiver))
                },
                &|object, class| {
                    self.substituting(call, held, || match self.method(class, &attr.attr) {
                        // The checker binds the arguments to the method of
                        // the type of the receiver.
                        Some(method) if method.kind == MethodKind::Instance => {
                            self.call_positional(call, object, method)
                        }
                        Some(method) => self.call_method(call, attr, object, method),
                        None => {
                            for arg in &args {
                                self.expr(arg)?;
                            }
                            let field = (object, class, &*attr.attr);
                            Ok(self.call_of_field(field, self.site(call.range())))
                        }
                    })
                },
            )
        })
    }

    /// The types that the checker gives `node`, a union or one type.
    fn types_of(&self, node: &ast::Expr) -> Vec<Shape> {
        match expr_shape(self.model(), node) {
            Some(Shape::Union(types)) => types,
            shape => shape.into_iter().collect(),
        }
    }

    /// The `NamedTuple`s of the program with a method or a field in place of
    /// `attr`, a method of `tuple`, whose objects `value`, the value of
    /// `attr.value`, may be when its type is a tuple.
    fn named_tuples_with(&self, value: &Expr, attr: &ast::ExprAttribute) -> Vec<ClassId> {
        let name = attr.attr.as_str();
        if self.in_prelude() || !matches!(name, "count" | "index") {
            return Vec::new();
        }
        let mut classes = match self.tuple_object(value.rep()) {
            Some(class) if !self.replaces_tuple_method(class, name) => self.descendants(class),
            None if value.rep() == Rep::Uniform => {
                let types = self.types_of(&attr.value);
                let takes = |class: ClassId| {
                    types.iter().any(|shape| match shape {
                        Shape::Tuple(items) => items.len() == self.field_count(class),
                        Shape::TupleOf(_) => true,
                        _ => false,
                    })
                };
                (self.all_classes())
                    .filter(|&class| self.is_named_tuple_class(class) && takes(class))
                    .collect()
            }
            _ => Vec::new(),
        };
        classes.retain(|&class| self.replaces_tuple_method(class, name));
        classes
    }

    /// The `IntEnum`s, `IntFlag`s and `StrEnum`s of the program that
    /// define the method or the property `attr` of an `int` or of a `str`,
    /// and whose members `value`, the value of `attr.value`, may be.
    fn enums_with(&self, value: &Expr, attr: &ast::ExprAttribute) -> Vec<ClassId> {
        let name = attr.attr.as_str();
        // The code of CPython in C calls no method of the class.
        if self.in_prelude() || !matches!(value.rep(), Rep::Uniform | Rep::Str | Rep::StrOrNone) {
            return Vec::new();
        }
        let is_int = names::INT_ATTRIBUTES.contains(&name);
        let is_str = names::STR_ATTRIBUTES.contains(&name);
        let (ints, strs) = {
            let classes = self.classes.borrow();
            (classes.int_member.is_some(), classes.str_member.is_some())
        };
        if !(is_int && ints || is_str && strs) {
            return Vec::new();
        }
        let types = self.types_of(&attr.value);
        let number = |shape: &Shape| self.is_number_shape(Some(shape.clone()));
        let str = |shape: &Shape| matches!(self.primitive_shape(shape.clone()), Shape::Str);
        let mut classes = Vec::new();
        if is_int && types.iter().any(number) {
            classes
                .extend((self.all_classes()).filter(|&class| {
                    self.is_int_enum(class) && self.method(class, name).is_some()
                }));
        }
        if is_str && types.iter().any(str) {
            classes.extend(self.str_enums_with(name));
        }
        classes
    }

    /// The `StrEnum`s of the program that define the method `name`.
    pub(super) fn str_enums_with(&self, name: &str) -> Vec<ClassId> {
        (self.all_classes())
            .filter(|&class| self.is_str_enum(class) && self.method(class, name).is_some())
            .collect()
    }

    /// The test that `value` is a member of `class`, an `IntEnum`, an
    /// `IntFlag` or a `StrEnum`, or an object of `class`, a `NamedTuple`,
    /// and the member or the object.
    fn own_class_test(&self, value: &dyn Fn() -> Expr, class: ClassId, site: Site) -> (Expr, Expr) {
        if !self.is_str_enum(class) {
            let object = || Box::new(self.uniform(value()));
            let cond = Expr::IsExact {
                value: object(),
                class,
            };
            let object = Expr::AsExact {
                value: object(),
                class,
            };
            return (cond, object);
        }
        let str = || match value().rep() {
            Rep::Str => value(),
            _ => self.as_rep(self.uniform(value()), Rep::Str),
        };
        let cond = self.str_member_test(value(), class, None, site);
        (cond, self.member_object(str(), class, site))
    }

    /// What `own` gives for the object of `value` when its class is one of
    /// `classes`, and what `plain` gives for another value.
    pub(super) fn by_own_class(
        &self,
        (value, classes): (Expr, Vec<ClassId>),
        (node, site): (&impl Ranged, Site),
        plain: &dyn Fn(Expr) -> Result<Expr, Error>,
        own: &dyn Fn(Expr, ClassId) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        let mut stmts = Vec::new();
        let held = self.hold(&mut stmts, value);
        let mut result = plain(read(held))?;
        for class in classes {
            let (cond, object) = self.own_class_test(&|| read(held), class, site);
            let value = own(object, class)?;
            let rep = (self.join(value.rep(), result.rep()))
                .ok_or_else(|| unsupported(node, "a method of a subclass with this result"))?;
            let coerce = |value| self.coerce(value, rep).expect("the join holds both");
            result = Expr::IfElse {
                cond: Box::new(cond),
                then: Box::new(coerce(value)),
                else_: Box::new(coerce(result)),
            };
        }
        Ok(Expr::block(stmts, result))
    }

    /// Returns `true` if `class`, a tuple, has a method or a field `name` of
    /// its own, `false` when `name` is the method of `tuple`.
    pub(super) fn replaces_tuple_method(&self, class: ClassId, name: &str) -> bool {
        self.method(class, name).is_some()
            || self.classes.borrow().field_index(class, name).is_some()
    }

    /// The call of the field `name` of `object`, an object of `class`, a
    /// `NamedTuple`, in place of the method of `tuple`. CPython refuses the
    /// call of a value that is not callable, and the program stops with a
    /// limit at a value that may be, since the checker read the call as the
    /// one of the method.
    pub(super) fn call_of_field(
        &self,
        (object, class, name): (Expr, ClassId, &str),
        site: Site,
    ) -> Expr {
        let (index, shape) = {
            let classes = self.classes.borrow();
            let index = classes.field_index(class, name).expect("a field") as usize;
            (index, classes.get(class).shapes.get(index).cloned())
        };
        if !shape.is_some_and(|shape| self.is_never_callable(shape)) {
            let text = "a call of a field of a NamedTuple with the name of a method of tuple";
            return self.raising(self.limit(text, site), Rep::Int);
        }
        let value = self.field_at(object, class, index);
        let args = vec![self.uniform(value)];
        self.prelude_call_at("sequence", "not_callable", args, site)
            .expect("a function of the prelude")
    }

    /// Returns `true` if no value of the type `shape` is callable, `false`
    /// when one may be.
    fn is_never_callable(&self, shape: Shape) -> bool {
        if let Shape::Union(shapes) = shape {
            return (shapes.into_iter()).all(|shape| self.is_never_callable(shape));
        }
        let number = self.is_number_shape(Some(shape.clone()));
        match self.value_rep(Some(shape)) {
            Some(Rep::Object(class) | Rep::ObjectOrNone(class)) => (self.descendants(class))
                .into_iter()
                .all(|class| self.method(class, "__call__").is_none()),
            Some(Rep::Uniform) => number,
            Some(Rep::Func(_)) | None => false,
            Some(_) => true,
        }
    }

    /// [`Self::method_call_on`] for a receiver whose class adds no method
    /// that its type does not tell.
    fn plain_method_call(
        &self,
        call: &ast::ExprCall,
        attr: &ast::ExprAttribute,
        receiver: Expr,
    ) -> Result<Expr, Error> {
        let name = attr.attr.as_str();
        let missing = || format!("'NoneType' object has no attribute '{name}'");
        // A method or a field of a `NamedTuple` comes before the methods of
        // `tuple`.
        if let Some(class) = self.tuple_object(receiver.rep())
            && !self.replaces_tuple_method(class, name)
        {
            return self.tuple_method(call, attr, self.not_none(receiver, missing(), attr));
        }
        // `sort` takes a key, and its items need an order, which a method
        // of `List` cannot ask of them.
        if name == "sort" && self.list_object(receiver.rep()).is_some() {
            return self.list_sort(
                call,
                self.item_of(&attr.value),
                self.not_none(receiver, missing(), attr),
            );
        }
        if let Some(class) = receiver.rep().class()
            && let Some(special) = self.special_method(class, name)
        {
            return self.special_call(
                call,
                (special, name),
                (&attr.value, receiver),
                &call.arguments.args,
            );
        }
        // An exception has no generic method, and its `__init__` takes
        // `*args`, as a method of the program does.
        if let Some(class) = receiver.rep().class()
            && let Some(file) = self.copy_file(class)
            && !self.is_exception_copy(class)
        {
            return self.copy_method_call(
                call,
                (attr, &call.arguments.args),
                receiver,
                (class, file),
            );
        }
        let mut receiver = receiver;
        if let Rep::Object(class) = receiver.rep() {
            if let Some(method) = self.method(class, name) {
                return self.call_method(call, attr, receiver, method);
            }
            // A field that holds a function or an object with `__call__`.
            // CPython binds a function in an attribute of the class to the
            // object, so the attribute of the class has to hold an object.
            let field = {
                let classes = self.classes.borrow();
                match classes.inherited(class, name) {
                    Some(inherited) => matches!(inherited.rep, Rep::Object(_)),
                    None => classes.field_index(class, name).is_some(),
                }
            };
            if field {
                let callee = self.object_attribute(&call.func, attr, receiver, class)?;
                return self.call_callee(call, callee);
            }
            // A union of classes whose nearest class lacks the method takes
            // the value apart as a uniform value.
            if self.attribute_union(&attr.value, name).is_some() {
                receiver = self.uniform(receiver);
            }
        }
        if receiver.rep() == Rep::Uniform
            && let Some(protocol) = self.protocol_of(&*attr.value)
        {
            return self.protocol_call(call, attr, receiver, &protocol);
        }
        if receiver.rep() == Rep::Uniform
            && let Some(structure) = self.structure(&attr.value)
        {
            return self.structural_attr_call(call, attr, (receiver, structure));
        }
        if receiver.rep() == Rep::Uniform
            && let Some(types) =
                expr_shape(self.model(), &*attr.value).and_then(|shape| self.members(shape))
        {
            return self.union_method_call(call, attr, receiver, types);
        }
        let class = match receiver.rep() {
            Rep::Str => "str",
            Rep::Int | Rep::Bool => "int",
            Rep::Float => "float",
            _ => "",
        };
        let module = builtin_module(class, name)
            .ok_or_else(|| unsupported(call, "a call of this method"))?;
        let unit = self
            .prelude_unit(module)
            .ok_or_else(|| unsupported(call, "a call of this method"))?;
        self.bound_call(call, (unit, name), Some(receiver))
    }

    /// The call `call` of the method `attr` on `receiver`, a uniform value
    /// of one of `types`, as the method of the type of the value.
    fn union_method_call(
        &self,
        call: &ast::ExprCall,
        attr: &ast::ExprAttribute,
        receiver: Expr,
        types: Vec<Shape>,
    ) -> Result<Expr, Error> {
        let reps = self
            .member_reps(types)
            .filter(|reps| !reps.contains(&Rep::None))
            .ok_or_else(|| unsupported(call, "a call of a method on this union"))?;
        let args = arg_values(call);
        // CPython looks the method up before the arguments run, and an
        // argument that the split holds runs before it.
        if reps.iter().any(|rep| lacks_method(*rep, &attr.attr))
            && !args.iter().all(|arg| is_plain(arg))
        {
            return Err(unsupported(
                call,
                "a call with these arguments of a method that a type of the value lacks",
            ));
        }
        self.hold_after(receiver, &args, |receiver, held| {
            self.by_reps_as(call, [(receiver, reps.clone())], &|[object]| {
                if let Some(raise) = self.missing_method(call, attr, object.rep()) {
                    return Ok(raise);
                }
                self.substituting(call, held, || self.plain_method_call(call, attr, object))
            })
        })
    }

    /// The `AttributeError` of `call`, the call of the method `attr` on a
    /// value of `rep`, when the type of `rep` has no attribute of that
    /// name, and `None` otherwise. The checker accepts an `int` where the
    /// program asks for a `float`, which has methods that an `int` lacks,
    /// as `hex`.
    fn missing_method(
        &self,
        call: &ast::ExprCall,
        attr: &ast::ExprAttribute,
        rep: Rep,
    ) -> Option<Expr> {
        let name = attr.attr.as_str();
        if !lacks_method(rep, name) {
            return None;
        }
        let ret = self.value_rep(expr_shape(self.model(), call))?;
        let text = format!("'{}' object has no attribute '{name}'", primitive_name(rep));
        let body = vec![
            self.raise_stmt(Class::AttributeError, Some(Expr::Str(text)), Site::NONE),
            Stmt::Unreachable,
        ];
        let func = self.generated(Vec::new(), ret, body);
        Some(generated_call(
            func,
            Vec::new(),
            ret,
            self.site(attr.range()),
        ))
    }

    /// `expr`, the property `attr` of `number`, as the call of the function
    /// of the same name in the module of its type in the prelude. The
    /// checker gives a method a type of its own, and a property the type
    /// of its value. A uniform number takes the function of its class.
    pub(super) fn number_property(
        &self,
        expr: &ast::Expr,
        attr: &ast::ExprAttribute,
        number: Expr,
    ) -> Result<Expr, Error> {
        let name = attr.attr.as_str();
        let value = matches!(
            expr_shape(self.model(), expr),
            Some(shape) if !matches!(shape, Shape::BoundMethod(..) | Shape::Function(_))
        );
        if !value || name.starts_with('_') {
            return Err(unsupported(expr, "this attribute"));
        }
        let own = self.enums_with(&number, attr);
        if own.is_empty() {
            return self.plain_property(expr, attr, number);
        }
        self.by_own_class(
            (number, own),
            (attr, self.site(attr.range())),
            &|number| self.plain_property(expr, attr, number),
            &|object, class| self.object_attribute(expr, attr, object, class),
        )
    }

    /// [`Self::number_property`] for a number of a class of Python.
    fn plain_property(
        &self,
        expr: &ast::Expr,
        attr: &ast::ExprAttribute,
        number: Expr,
    ) -> Result<Expr, Error> {
        let name = attr.attr.as_str();
        if number.rep() == Rep::Uniform {
            let reps = self
                .number_reps(expr_shape(self.model(), &*attr.value))
                .expect("a uniform number");
            return self.by_reps_as(expr, [(number, reps)], &|[number]| {
                self.plain_property(expr, attr, number)
            });
        }
        let (module, attributes) = match number.rep() {
            Rep::Float => ("float", names::FLOAT_ATTRIBUTES),
            _ => ("int", names::INT_ATTRIBUTES),
        };
        if !attributes.contains(&name) {
            return Err(unsupported(expr, "this attribute"));
        }
        self.prelude_call(expr, module, name, vec![number])
    }

    /// The call of the function `name` of `unit`, a module of the prelude,
    /// for `call`, a call of a builtin function or of a method on
    /// `receiver`, which takes the first parameter. The checker binds each
    /// argument to a parameter of the function in the stubs. A positional
    /// argument goes to the parameter in its place, and a keyword argument
    /// to the parameter of the same name in the prelude. A parameter
    /// without an argument takes its default.
    pub(super) fn bound_call(
        &self,
        call: &ast::ExprCall,
        (unit, name): (&'a Unit<'a, 'db>, &str),
        receiver: Option<Expr>,
    ) -> Result<Expr, Error> {
        let what = match receiver {
            Some(_) => "method",
            None => "function",
        };
        let def = *unit
            .defs
            .get(name)
            .ok_or_else(|| unsupported(call, &format!("a call of this {what}")))?;
        let params: Vec<Param> = params_of(def).collect();
        let bindings = call_bindings(self.model(), call)
            .ok_or_else(|| unsupported(call, "a call with these arguments"))?;
        // `join` makes a list of an iterable that is not a list first, from
        // its iterator, as `PySequence_Fast` does.
        let join = unit.prelude() == Some("str") && name == "join";
        let mut slots: Vec<Option<u32>> = params.iter().map(|_| None).collect();
        let first = usize::from(receiver.is_some());
        let mut args: Vec<Expr> = receiver.into_iter().collect();
        let mut kinds = vec![ArgKind::Other; args.len()];
        if let (1, Some(slot)) = (first, slots.first_mut()) {
            *slot = Some(0);
        }
        for (i, arg) in call.arguments.iter_source_order().enumerate() {
            // A positional parameter of the stubs may have another name in
            // the prelude, and a keyword argument has to find its name.
            let param = match arg {
                ast::ArgOrKeyword::Arg(_) => Some(i + first),
                ast::ArgOrKeyword::Keyword(_) => bindings
                    .get(i)
                    .and_then(|binding| binding.parameter_name.as_deref())
                    .and_then(|bound| {
                        params.iter().skip(first).position(|param| {
                            param.kind.takes_name() && param.name().as_str() == bound
                        })
                    })
                    .map(|param| param + first),
            };
            let Some(slot) = param
                .and_then(|param| slots.get_mut(param))
                .filter(|slot| slot.is_none())
            else {
                return Err(unsupported(
                    call,
                    &format!("a call of this {what} with these arguments"),
                ));
            };
            *slot = Some(u32::try_from(args.len()).expect("fewer than 2^32 arguments"));
            args.push(match arg.value() {
                value if join => {
                    let items = self.expr(value)?;
                    match self.list_class(items.rep()) {
                        Some(_) => items,
                        None => {
                            let it =
                                self.iter_twice(value, items, true, self.site(call.range()))?;
                            self.module_call(call, "list", "items_of", vec![it])?
                        }
                    }
                }
                value => self.expr(value)?,
            });
            kinds.push(self.arg_kind(arg.value()));
        }
        for (slot, param) in slots.iter_mut().zip(&params) {
            if slot.is_none() {
                let default = param.default().and_then(literal).ok_or_else(|| {
                    unsupported(call, &format!("a call of this {what} with these arguments"))
                })?;
                *slot = Some(u32::try_from(args.len()).expect("fewer than 2^32 arguments"));
                args.push(default);
                kinds.push(ArgKind::Other);
            }
        }
        let order: Vec<u32> = slots
            .into_iter()
            .map(|slot| slot.expect("an argument for each parameter"))
            .collect();
        let reps: Vec<Rep> = order
            .iter()
            .filter_map(|arg| args.get(*arg as usize))
            .map(Expr::rep)
            .collect();
        let (func, params) = self
            .prelude_for(call, unit, name, &reps, &[])?
            .ok_or_else(|| unsupported(call, &format!("a call of this {what}")))?;
        let sig = self.funcs.borrow().get(func).clone();
        let mut param_of = vec![0; args.len()];
        for (param, arg) in order.iter().enumerate() {
            if let Some(slot) = param_of.get_mut(*arg as usize) {
                *slot = param;
            }
        }
        let args = (args.into_iter().zip(kinds))
            .zip(param_of)
            .map(|((value, kind), param)| {
                sig.params
                    .get(param)
                    .zip(params.0.get(param))
                    .and_then(|(rep, shape)| self.prelude_arg(value, (*rep, shape), kind, call))
                    .ok_or_else(|| unsupported(call, "an argument of this type"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let in_place = order.iter().map(|arg| *arg as usize).eq(0..args.len());
        Ok(Expr::Call {
            func,
            args,
            order: (!in_place).then_some(order),
            rep: sig.ret,
            site: self.call_site(func, call),
            check: None,
        })
    }

    /// The call of the method of `attr` through `receiver`, an object of
    /// `class`, a copy of a generic class of the prelude in `file`, with
    /// `args` after the receiver. The call takes the method of the class
    /// directly, with the arguments as a call of a method of a builtin type
    /// takes them.
    pub(super) fn copy_method_call(
        &self,
        call: &ast::ExprCall,
        (attr, args): (&ast::ExprAttribute, &[ast::Expr]),
        receiver: Expr,
        (class, file): (ClassId, File),
    ) -> Result<Expr, Error> {
        let name = attr.attr.as_str();
        let mut method = self
            .method(class, name)
            .ok_or_else(|| unsupported(call, "a call of this method"))?;
        // A call with one more argument goes to the method that takes a
        // default, as `get_or` for `get`, and a default of `None` to the
        // method without it, as `get_or_none`, since a type variable never
        // stands for `None`.
        let mut args = args;
        if args.len() >= method.def.parameters.args.len() {
            let none = match args {
                [rest @ .., ast::Expr::NoneLiteral(_)] => self
                    .method(class, &format!("{name}_or_none"))
                    .map(|method| (rest, method)),
                _ => None,
            };
            if let Some((rest, with_none)) = none {
                (args, method) = (rest, with_none);
            } else if let Some(with_default) = self.method(class, &format!("{name}_or")) {
                method = with_default;
            }
        }
        let refused = || unsupported(call, "a call of this method with these arguments");
        let params: Vec<Param> = params_of(method.def).collect();
        // A generic method takes its type variables from the arguments by
        // place.
        let keywords = !call.arguments.keywords.is_empty();
        if args.len() >= params.len() || (method.func.is_none() && keywords) {
            return Err(refused());
        }
        let text = format!("'NoneType' object has no attribute '{name}'");
        let mut given = vec![self.not_none(receiver, text, attr)];
        let mut kinds = vec![ArgKind::Other];
        for arg in args {
            given.push(self.expr(arg)?);
            kinds.push(self.arg_kind(arg));
        }
        // The argument of each parameter, by its place in `given`, which
        // keeps the order of the source.
        let mut slots: Vec<Option<u32>> = (0..params.len())
            .map(|param| {
                (param < given.len())
                    .then(|| u32::try_from(param).expect("fewer than 2^32 arguments"))
            })
            .collect();
        for keyword in &call.arguments.keywords {
            let param = (keyword.arg.as_ref())
                .and_then(|bound| {
                    params.iter().position(|param| {
                        param.kind.takes_name() && param.name().as_str() == bound.as_str()
                    })
                })
                .filter(|param| slots.get(*param).is_some_and(Option::is_none))
                .ok_or_else(refused)?;
            push_arg(&mut slots, param, &mut given, self.expr(&keyword.value)?);
            kinds.push(self.arg_kind(&keyword.value));
        }
        // A missing argument takes the default of its parameter, and `None`
        // stands for a default that is not a literal.
        for (i, param) in params.iter().enumerate() {
            if slots.get(i).is_some_and(Option::is_none) {
                let default = param.default().and_then(literal).unwrap_or(Expr::None);
                push_arg(&mut slots, i, &mut given, default);
                kinds.push(ArgKind::Other);
            }
        }
        let order: Vec<u32> = slots.into_iter().flatten().collect();
        let func = match method.func {
            Some(_) => self.dispatched(class, method),
            None => {
                let args = self.method_type_args(args, method.def)?;
                self.generic_copy_method(class, method.def, args)
            }
        };
        let unit = self.prelude_unit_of(file);
        let info = function_info(unit.model, method.def).expect("a method of the prelude");
        let shapes: Vec<Shape> = info.params.into_iter().map(|param| param.shape).collect();
        let mut given: Vec<Option<(Expr, ArgKind)>> =
            given.into_iter().zip(kinds).map(Some).collect();
        let (by_param, kinds): (Vec<Expr>, Vec<ArgKind>) = (order.iter())
            .map(|arg| {
                (given.get_mut(*arg as usize))
                    .and_then(Option::take)
                    .expect("one parameter for each argument")
            })
            .unzip();
        let args = self.prelude_args(
            call,
            (func, &shapes),
            (by_param, &kinds),
            "a call of this method with these arguments",
        )?;
        // The arguments go in the order of the source, and `order` gives the
        // argument of each parameter.
        let mut in_source: Vec<(u32, Expr)> = order.iter().copied().zip(args).collect();
        in_source.sort_by_key(|(place, _)| *place);
        let args: Vec<Expr> = in_source.into_iter().map(|(_, arg)| arg).collect();
        Ok(Expr::Call {
            func,
            order: in_place(order, args.len()),
            args,
            rep: self.funcs.borrow().get(func).ret,
            site: self.call_site(func, call),
            check: None,
        })
    }

    /// What each type variable of `def`, a generic method of a copy of a
    /// generic class of the prelude, stands for in a call with `args` after
    /// the receiver. A type variable stands for the type of the argument of
    /// the parameter that it annotates.
    fn method_type_args(
        &self,
        args: &[ast::Expr],
        def: &ast::StmtFunctionDef,
    ) -> Result<Vec<TypeArg>, Error> {
        let params = def
            .type_params
            .iter()
            .flat_map(|params| &params.type_params);
        params
            .map(|param| {
                let name = param.name().as_str();
                let arg = def
                    .parameters
                    .args
                    .iter()
                    .skip(1)
                    .zip(args)
                    .find_map(|(param, arg)| match param.parameter.annotation.as_deref() {
                        Some(ast::Expr::Name(annotation)) if annotation.id.as_str() == name => {
                            Some(arg)
                        }
                        _ => None,
                    })
                    .expect("a type variable of a method that a parameter takes");
                expr_shape(self.model(), arg)
                    .and_then(|shape| self.type_arg(shape))
                    .ok_or_else(|| unsupported(arg, "an argument of this type"))
            })
            .collect()
    }

    /// A call of `def`, a generic function of the prelude, from the code of
    /// the prelude, with positional arguments.
    pub(super) fn generic_call(&self, call: &ast::ExprCall, def: &DefId) -> Result<Expr, Error> {
        if !call.arguments.keywords.is_empty() {
            return Err(unsupported(call, "a call with these arguments"));
        }
        let given = call
            .arguments
            .args
            .iter()
            .map(|arg| self.expr(arg))
            .collect::<Result<Vec<_>, _>>()?;
        let unit = self.prelude_unit_of(def.file);
        let (func, args) = self
            .generic_args(
                call,
                (unit, &def.name),
                given,
                "a call with these arguments",
            )?
            .expect("a function of the prelude");
        let site = self.call_site(func, call);
        Ok(self.prelude_call_of(func, args, site))
    }

    /// The call at `node` of the function `name` of the module `list` of
    /// the prelude with `args`, in the copy for the reps of `args`.
    pub(super) fn list_call(
        &self,
        node: &impl Ranged,
        name: &str,
        args: Vec<Expr>,
    ) -> Result<Expr, Error> {
        self.module_call(node, "list", name, args)
    }

    /// [`Self::list_call`] with the call at `site`.
    pub(super) fn list_call_at(
        &self,
        node: &impl Ranged,
        name: &str,
        args: Vec<Expr>,
        site: Site,
    ) -> Result<Expr, Error> {
        self.module_call_at("list", node, name, args, site)
    }

    /// [`Self::list_call_at`] of the function `name` of the module
    /// `module` of the prelude.
    pub(super) fn module_call_at(
        &self,
        module: &str,
        node: &impl Ranged,
        name: &str,
        args: Vec<Expr>,
        site: Site,
    ) -> Result<Expr, Error> {
        let (func, args) = self.module_args(module, node, name, args)?;
        let raises = self.funcs.borrow().raises.get(func.index()).copied();
        Ok(self.prelude_call_of(func, args, raises.unwrap_or(true).then_some(site)))
    }

    /// The call at `node` of the function `name` of the module `module` of
    /// the prelude with `args`, in the copy for the reps of `args`.
    pub(super) fn module_call(
        &self,
        node: &impl Ranged,
        module: &str,
        name: &str,
        args: Vec<Expr>,
    ) -> Result<Expr, Error> {
        let (func, args) = self.module_args(module, node, name, args)?;
        let site = self.call_site(func, node);
        Ok(self.prelude_call_of(func, args, site))
    }

    /// The function `name` of the module `module` of the prelude, in the
    /// copy for the reps of `given`, with `given`
    /// as its arguments.
    fn module_args(
        &self,
        module: &str,
        node: &impl Ranged,
        name: &str,
        given: Vec<Expr>,
    ) -> Result<(FuncId, Vec<Expr>), Error> {
        let unit = self.prelude_unit(module).expect("a module of the prelude");
        let found = self.generic_args(node, (unit, name), given, "a call with these arguments")?;
        Ok(found.expect("a function of the module"))
    }

    /// The function `name` of `unit`, a module of the prelude, in the copy
    /// for the reps of `given`, with `given` as its arguments, as
    /// [`Self::prelude_args`] converts them for the call at `node`. `None`
    /// when the module has no such function.
    fn generic_args(
        &self,
        node: &impl Ranged,
        (unit, name): (&'a Unit<'a, 'db>, &str),
        given: Vec<Expr>,
        count: &str,
    ) -> Result<Option<(FuncId, Vec<Expr>)>, Error> {
        let reps: Vec<Rep> = given.iter().map(Expr::rep).collect();
        let Some((func, params)) = self.prelude_for(node, unit, name, &reps, &given)? else {
            return Ok(None);
        };
        let args = self.prelude_args(node, (func, &params.0), (given, &[]), count)?;
        Ok(Some((func, args)))
    }

    /// `given` as the arguments of `func`, a function of the prelude whose
    /// parameters have the declared types `shapes`, for the call at `node`.
    /// A number of arguments that does not fit is `count`, a construct that
    /// the compiler does not support.
    /// `kinds` gives the [`ArgKind`] of each argument, and an argument
    /// without an entry is [`ArgKind::Other`].
    fn prelude_args(
        &self,
        node: &impl Ranged,
        (func, shapes): (FuncId, &[Shape]),
        (given, kinds): (Vec<Expr>, &[ArgKind]),
        count: &str,
    ) -> Result<Vec<Expr>, Error> {
        let params = self.funcs.borrow().get(func).params.clone();
        if given.len() != params.len() {
            return Err(unsupported(node, count));
        }
        (given.into_iter().zip(params.iter().zip(shapes)).enumerate())
            .map(|(i, (value, (rep, shape)))| {
                let kind = kinds.get(i).copied().unwrap_or(ArgKind::Other);
                self.prelude_arg(value, (*rep, shape), kind, node)
                    .ok_or_else(|| unsupported(node, "an argument of this type"))
            })
            .collect()
    }

    /// The `repr` of `value`, a list or a list or `None`, at `site`, which
    /// the module `list` of the prelude gives.
    pub(super) fn list_repr(&self, value: Expr, site: Site) -> Result<Expr, Error> {
        let name = match value.rep() {
            Rep::Object(_) => "repr_of",
            _ => "repr_or_none",
        };
        self.list_call_at(&TextRange::default(), name, vec![value], site)
    }

    /// Lowers the function of the module `list` of the prelude that gives
    /// the `repr` of a list of `rep`, which the `str` of the class `List`
    /// calls when the program writes the list. A list of a value without a
    /// `repr` fails here, at the write, and not in the code of the class.
    pub(super) fn list_repr_func(&self, rep: Rep) -> Result<(), Error> {
        let unit = self
            .prelude_unit("list")
            .expect("the module list of the prelude");
        let object = self.list_class(rep).map(Rep::Object).expect("a list");
        self.prelude_for(&TextRange::default(), unit, "repr_of", &[object], &[])?
            .expect("the repr of a list");
        Ok(())
    }

    /// Returns `true` if `def` is a generic function of the prelude,
    /// `false` otherwise.
    pub(super) fn is_generic(&self, def: &DefId) -> bool {
        self.prelude
            .iter()
            .find(|unit| unit.file == def.file)
            .and_then(|unit| unit.defs.get(def.name.as_str()))
            .is_some_and(|def| def.type_params.is_some())
    }

    /// `other`, a value of any rep, as an object of `class` when its class
    /// is exactly `class`, and `None` otherwise, as an object or `None`.
    fn exact_of(&self, class: ClassId, other: Expr) -> Expr {
        let rep = Rep::ObjectOrNone(class);
        let other = self.coerce(other, Rep::Uniform).expect("a value as object");
        let body = vec![
            if_exact(
                || param(0, Rep::Uniform),
                class,
                |found| {
                    vec![Stmt::Return(Some(
                        self.coerce(found, rep)
                            .expect("an object as an object or None"),
                    ))]
                },
            ),
            Stmt::Return(Some(
                self.coerce(Expr::None, rep)
                    .expect("None as an object or None"),
            )),
        ];
        let func = self.generated(vec![Rep::Uniform], rep, body);
        generated_call(func, vec![other], rep, Site::NONE)
    }

    /// `intrinsic` at `range` of `x`, one of the classes `xs`, and `y`,
    /// one of `ys`.
    fn operator_intrinsic(
        &self,
        intrinsic: OperatorIntrinsic,
        range: TextRange,
        x: (Expr, Vec<ClassId>),
        y: (Expr, Vec<ClassId>),
    ) -> Result<Expr, Error> {
        match intrinsic {
            OperatorIntrinsic::Special(op, side) => self.special_of(&range, (op, side), x, y),
            OperatorIntrinsic::ReflectedFirst(op) => Ok(self.reflected_first(op, x, y)),
            OperatorIntrinsic::ObjectEq(op) => self.object_eq_of(op, x, y),
            OperatorIntrinsic::SameClass => Ok(self.same_class(x, y)),
        }
    }

    /// The code of a function of two operands of `reps` that gives
    /// [`Self::operator_intrinsic`] of them.
    fn operator_code(
        &self,
        intrinsic: OperatorIntrinsic,
        range: TextRange,
        reps: [Rep; 2],
        (xs, ys): (Vec<ClassId>, Vec<ClassId>),
    ) -> Result<Vec<Stmt>, Error> {
        let (x, y) = (param(0, reps[0]), param(1, reps[1]));
        Ok(match intrinsic {
            OperatorIntrinsic::Special(op, side) => {
                return self.special_code(&range, (op, side), reps, (&xs, &ys));
            }
            OperatorIntrinsic::ReflectedFirst(op) => {
                class_pairs_body(reps, self.reflected_pairs(op, &xs, &ys))
            }
            OperatorIntrinsic::ObjectEq(op) => {
                vec![Stmt::Return(Some(self.object_eq_of(
                    op,
                    (x, xs),
                    (y, ys),
                )?))]
            }
            OperatorIntrinsic::SameClass => class_pairs_body(reps, same_pairs(&xs, &ys)),
        })
    }

    /// The name of the class of `value`, the argument at `node`, as
    /// `type(x).__name__` gives it. `site` is the site of the call of the
    /// function that tests the class.
    pub(super) fn type_name(
        &self,
        value: Expr,
        node: &ast::Expr,
        site: Site,
    ) -> Result<Expr, Error> {
        self.class_test(Leaf::Name, value, node, site)
    }

    /// The class of `value`, the argument at `node`, as `type(x)` and
    /// `x.__class__` give it, where `result` is the shape of the whole
    /// expression. `site` is the site of the call of the function that
    /// tests the class.
    pub(super) fn type_of(
        &self,
        value: Expr,
        node: &ast::Expr,
        result: Option<Shape>,
        site: Site,
    ) -> Result<Expr, Error> {
        // The checker gives `type` for the class of a `TypedDict`.
        if let Some(Shape::Class(class)) = expr_shape(self.model(), node)
            && self.is_typed_dict_class(&class)
        {
            return Ok(Expr::after(value, self.builtin_object("_TypedDictMeta")));
        }
        // The checker knows the exact class.
        if let Some(Shape::Class(class)) = result {
            let id = self.classes.borrow().ids.get(&class).copied();
            if let Some(id) = id
                && self.has_value(id)
            {
                return Ok(Expr::after(value, self.value_of_class(id, site)));
            }
            if self.is_builtin_class(&class) {
                return Ok(Expr::after(value, self.builtin_object(&class.name)));
            }
        }
        self.class_test(Leaf::Object, value, node, site)
    }

    /// What `leaf` gives for the class of `value`, the argument at `node`.
    /// `site` is the site of the call of the function that tests the
    /// class.
    fn class_test(
        &self,
        leaf: Leaf,
        value: Expr,
        node: &ast::Expr,
        site: Site,
    ) -> Result<Expr, Error> {
        let rep = value.rep();
        if let Rep::Func(_) = rep {
            let mut stmts = Vec::new();
            let held = self.hold(&mut stmts, value);
            return Ok(Expr::block(
                stmts,
                self.func_class(leaf, site, || read(held)),
            ));
        }
        let fixed = match rep {
            Rep::Int => Some("int"),
            Rep::Float => Some("float"),
            Rep::Bool => Some("bool"),
            Rep::None => Some("NoneType"),
            _ => None,
        };
        if let Some(name) = fixed {
            return Ok(Expr::after(value, self.leaf_named(leaf, name)));
        }
        if rep == Rep::Str {
            return Ok(self.leaf_str(leaf, value));
        }
        if let Rep::Object(class) = rep
            && !self.has_subclass(class)
        {
            return Ok(self.leaf_class(leaf, class, value));
        }
        let shape = expr_shape(self.model(), node);
        // Only an object of a class that the program makes reaches the
        // test, and the late function sees a class that the program makes
        // later.
        let classes = move |this: &Self| {
            let classes = this.classes_of(rep, || shape.clone());
            match rep {
                Rep::Object(_) | Rep::ObjectOrNone(_) => {
                    this.reads_classes.set(true);
                    let made = this.made_classes();
                    classes
                        .into_iter()
                        .filter(|class| made.contains(class))
                        .collect()
                }
                _ => classes,
            }
        };
        let found = self.reading_classes(|| classes(self));
        let ret = match leaf {
            Leaf::Name | Leaf::Traceback => Rep::Str,
            Leaf::Object => Rep::Object(self.type_class()),
        };
        self.late_call(
            node,
            (vec![value], ret, site),
            found,
            classes,
            move |this, classes| Ok(this.class_test_body(leaf, rep, classes)),
        )
    }

    /// The code of a function that gives what `leaf` gives for the class
    /// of its parameter, a value of `rep` that may be an object of each
    /// class of `classes`.
    fn class_test_body(&self, leaf: Leaf, rep: Rep, classes: Vec<ClassId>) -> Vec<Stmt> {
        let give = |value: Expr| Stmt::Return(Some(value));
        let mut body = Vec::new();
        if matches!(rep, Rep::StrOrNone | Rep::ObjectOrNone(_) | Rep::Uniform) {
            body.push(Stmt::If {
                cond: Expr::IsNone(Box::new(param(0, rep))),
                then: vec![give(self.leaf_named(leaf, "NoneType"))],
                else_: Vec::new(),
            });
        }
        let str = || self.leaf_str(leaf, self.narrow(param(0, rep), Rep::Str, Site::NONE));
        if rep == Rep::StrOrNone {
            body.push(give(str()));
        }
        let object = || match rep {
            Rep::ObjectOrNone(class) => Expr::Narrow {
                value: Box::new(param(0, rep)),
                rep: Rep::Object(class),
            },
            _ => param(0, rep),
        };
        let arms = classes.into_iter().map(|class| (class, class));
        body.push(switch(object, arms, |class, found| {
            vec![give(self.leaf_class(leaf, class, found))]
        }));
        if rep == Rep::Uniform {
            body.extend(primitive_tests(
                || param(0, rep),
                |primitive| match primitive {
                    Rep::Str => vec![give(str())],
                    _ => vec![give(self.leaf_named(leaf, primitive_name(primitive)))],
                },
            ));
            // A uniform value that is no object and no primitive is a function.
            body.push(give(self.func_class(leaf, Site::NONE, || param(0, rep))));
        } else {
            body.push(Stmt::Unreachable);
        }
        body
    }

    /// What `leaf` gives for the class of `func`, a function or a bound
    /// method. CPython has two classes for the methods of the objects of C,
    /// `builtin_function_or_method` and `builtin_method`, which depend on
    /// how the C declares the method, so such a method stops the program.
    fn func_class(&self, leaf: Leaf, site: Site, func: impl Fn() -> Expr) -> Expr {
        Expr::IfElse {
            cond: Box::new(Expr::IsBound(Box::new(func()))),
            then: Box::new(Expr::block(
                vec![Stmt::If {
                    cond: Expr::IsBuiltinMethod(Box::new(func())),
                    then: vec![self.raise_stmt(
                        Class::Limit,
                        Some(Expr::Str(
                            "the type of a method of a builtin type".to_owned(),
                        )),
                        site,
                    )],
                    else_: Vec::new(),
                }],
                self.leaf_named(leaf, "method"),
            )),
            else_: Box::new(match leaf {
                Leaf::Name | Leaf::Traceback => self.func_type_name(func()),
                Leaf::Object => self.builtin_named(self.func_type_name(func())),
            }),
        }
    }

    /// What `leaf` gives for the builtin class `name`.
    fn leaf_named(&self, leaf: Leaf, name: &str) -> Expr {
        match leaf {
            Leaf::Name | Leaf::Traceback => Expr::Str(name.to_owned()),
            Leaf::Object => self.builtin_object(name),
        }
    }

    /// What `leaf` gives for the class of `value`, a `str`, which is a
    /// `StrEnum` for a member.
    fn leaf_str(&self, leaf: Leaf, value: Expr) -> Expr {
        match leaf {
            Leaf::Name | Leaf::Traceback => self.str_type_name(value),
            Leaf::Object => self.str_type(value),
        }
    }

    /// What `leaf` gives for `class`, the exact class of `object`.
    fn leaf_class(&self, leaf: Leaf, class: ClassId, object: Expr) -> Expr {
        match leaf {
            // The last line of CPython writes the `tp_name` of a class of C,
            // which is `re.PatternError` for the error of `re`.
            Leaf::Name => self.type_name_of(class, object),
            Leaf::Traceback if self.copy_file(class).is_some() => self.type_name_of(class, object),
            Leaf::Traceback => {
                let name = {
                    let classes = self.classes.borrow();
                    let declared = classes.get(class);
                    declared.unit().traceback_name(declared.name())
                };
                Expr::after(object, Expr::Str(name))
            }
            Leaf::Object => self.class_of_object(class, object),
        }
    }

    /// The number of `value`, the argument at `node` of `call`, a call of
    /// the intrinsic `number_by`, as a uniform value: what the first method
    /// of `names` that the class of an object of the program has gives, and
    /// `None` for a value of any other type.
    fn number_by(
        &self,
        call: &ast::ExprCall,
        value: Expr,
        node: &ast::Expr,
        names: &'static [&'static str],
    ) -> Result<Expr, Error> {
        let rep = arg_rep(value.rep());
        let shape = expr_shape(self.model(), node);
        let classes = move |this: &Self| {
            (this.classes_of(rep, || shape.clone()).into_iter())
                .filter_map(|class| {
                    let name =
                        (names.iter()).find(|name| this.program_method(class, name).is_some())?;
                    Some((class, *name))
                })
                .collect::<Vec<_>>()
        };
        let (found, any) = self.reading_classes(|| classes(self));
        let none = || (self.coerce(Expr::None, Rep::Uniform)).expect("a uniform value holds None");
        if found.is_empty() && !any {
            return Ok(Expr::after(value, none()));
        }
        let site = self.site(call.range());
        let body = move |this: &Self, classes: Vec<(ClassId, &'static str)>| {
            let arm = |name: &'static str, exact: Expr| {
                let class = exact.rep().class().expect("an object");
                let func = this.method(class, name).expect("a method").func();
                let ret = this.funcs.borrow().get(func).ret;
                let receiver = super::class::widen(exact, this.self_rep(func));
                let number = generated_call(func, vec![receiver], ret, Site::NONE);
                let number = this.coerce(number, Rep::Uniform).expect("a number");
                vec![Stmt::Return(Some(number))]
            };
            let none = this.coerce(Expr::None, Rep::Uniform);
            Ok(vec![
                switch(|| param(0, rep), classes, arm),
                Stmt::Return(none),
            ])
        };
        self.late_call(
            call,
            (vec![value], Rep::Uniform, site),
            (found, any),
            classes,
            body,
        )
    }

    /// The kind of `value` that `kind_of` of the intrinsics gives.
    pub(super) fn kind_of(&self, value: Expr) -> Expr {
        let rep = value.rep();
        let mut body = Vec::new();
        if PRIMITIVES.contains(&rep) {
            return Expr::after(value, Expr::Int(primitive_kind(rep)));
        }
        match rep {
            Rep::StrOrNone => body.push(Stmt::If {
                cond: Expr::IsNone(Box::new(param(0, rep))),
                then: vec![Stmt::Return(Some(Expr::Int(0)))],
                else_: vec![Stmt::Return(Some(Expr::Int(4)))],
            }),
            Rep::Uniform => {
                body = primitive_tests(
                    || param(0, rep),
                    |primitive| vec![Stmt::Return(Some(Expr::Int(primitive_kind(primitive))))],
                );
                body.push(Stmt::Return(Some(Expr::Int(0))));
            }
            _ => {
                return Expr::after(value, Expr::Int(0));
            }
        }
        let func = self.generated(vec![rep], Rep::Int, body);
        generated_call(func, vec![value], Rep::Int, Site::NONE)
    }

    /// `value`, which a test of the prelude found to be of `rep`. A value of
    /// a rep that never holds one of `rep` never gets past the test.
    pub(super) fn as_rep(&self, value: Expr, rep: Rep) -> Expr {
        if value.rep() == rep {
            return value;
        }
        if self.holds(value.rep(), rep) {
            return Expr::Narrow {
                value: Box::new(value),
                rep,
            };
        }
        let none = match rep {
            Rep::Bool => Expr::Bool(false),
            Rep::Float => Expr::Float(0.0),
            Rep::Str => Expr::Str(String::new()),
            _ => Expr::Int(0),
        };
        Expr::Block {
            stmts: vec![Stmt::Expr(value), Stmt::Unreachable],
            value: Box::new(none),
        }
    }

    /// Returns `true` if `shape` is the class `Op` of the intrinsics, whose
    /// value is an operator, `false` otherwise.
    pub(super) fn is_op(&self, shape: &Shape) -> bool {
        matches!(shape, Shape::Instance(class, _)
            if Some(class.file) == self.intrinsics && class.name == "Op")
    }

    /// The module of the prelude in `file`.
    pub(super) fn prelude_unit_of(&self, file: File) -> &'a Unit<'a, 'db> {
        self.prelude
            .iter()
            .find(|unit| unit.file == file)
            .expect("a module of the prelude")
    }

    /// The copy of `class` when it is a class of the prelude, and `None`
    /// otherwise.
    pub(super) fn prelude_copy_of(&self, class: &CheckerClass) -> Option<ClassId> {
        let unit = self.prelude.iter().find(|unit| unit.file == class.file)?;
        self.prelude_class_of(unit, &class.name)
    }

    /// The module `module` of the prelude.
    pub(super) fn prelude_unit(&self, module: &str) -> Option<&'a Unit<'a, 'db>> {
        self.prelude
            .iter()
            .find(|unit| unit.prelude() == Some(module))
    }

    /// Returns `true` if `file` is `exceptions.py` of the prelude, `false`
    /// otherwise.
    pub(super) fn is_exceptions_file(&self, file: File) -> bool {
        self.prelude_unit("exceptions")
            .is_some_and(|unit| unit.file == file)
    }

    /// The module `builtins` of the prelude, when it defines the builtin
    /// function `name`.
    pub(super) fn prelude_builtin(&self, name: &str) -> Option<&'a Unit<'a, 'db>> {
        self.prelude_unit("builtins")
            .filter(|unit| unit.defs.contains_key(name))
    }

    /// The function `name` of the module `module` of the prelude.
    pub(super) fn prelude_named(&self, module: &str, name: &str) -> Result<Option<FuncId>, Error> {
        match self.prelude_unit(module) {
            Some(unit) => self.prelude_func(unit.file, name),
            None => Ok(None),
        }
    }

    /// The call of `func`, a function of the prelude, with one argument for
    /// each parameter.
    fn prelude_call_of(&self, func: FuncId, args: Vec<Expr>, site: Option<Site>) -> Expr {
        let funcs = self.funcs.borrow();
        let sig = funcs.get(func);
        debug_assert!(
            args.iter().map(Expr::rep).eq(sig.params.iter().copied()),
            "the arguments of {}",
            sig.def
                .map_or("a function of the compiler", |def| def.name.as_str())
        );
        Expr::Call {
            func,
            order: None,
            args,
            rep: sig.ret,
            site,
            check: None,
        }
    }

    /// The function `name` of `unit`, a module of the prelude, for a call
    /// at `node` with arguments of `args`, with the declared type of each
    /// parameter and the names of its type variables. A generic function
    /// gives the copy for the reps that the arguments give to its type
    /// variables. `None` when the module has no such function.
    pub(super) fn prelude_for(
        &self,
        node: &impl Ranged,
        unit: &'a Unit<'a, 'db>,
        name: &str,
        args: &[Rep],
        given: &[Expr],
    ) -> Result<Option<(FuncId, Rc<PreludeParams>)>, Error> {
        let Some((name, def)) = unit.defs.get_key_value(name) else {
            return Ok(None);
        };
        let key = (unit.file, *name);
        let cached = self.prelude_params.borrow().get(&key).cloned();
        let params = match cached {
            Some(params) => params,
            None => {
                let info =
                    function_info(unit.model, def).ok_or_else(|| unsupported(node, "this call"))?;
                let shapes: Vec<Shape> = info.params.into_iter().map(|param| param.shape).collect();
                let names: Vec<String> = def
                    .type_params
                    .iter()
                    .flat_map(|params| &params.type_params)
                    .map(|param| param.name().to_string())
                    .collect();
                let params = Rc::new((shapes, names));
                self.prelude_params.borrow_mut().insert(key, params.clone());
                params
            }
        };
        let (shapes, names) = &*params;
        let types = type_map(
            names,
            shapes,
            args,
            |array| self.array_arg(array),
            |class, of| self.copy_args(self.copy_as(class, of)),
        )
        .ok_or_else(|| unsupported(node, "a call of a generic function with these types"))?;
        // An argument of the type `Op` is the code of an operator, which
        // the copy of the function takes.
        let ops = params_of(def)
            .zip(shapes)
            .enumerate()
            .filter(|(_, (_, shape))| self.is_op(shape))
            .map(|(i, (param, _))| {
                Op::of_expr(given.get(i))
                    .map(|op| (param.name().to_string(), op))
                    .ok_or_else(|| unsupported(node, "an operator that is not known"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let func = self
            .prelude_copy(unit.file, name, (types, ops))?
            .expect("a function of the module");
        Ok(Some((func, params)))
    }

    /// The function `name` of the module of the prelude in `file`, which
    /// the lowering lowers at the first call. `None` when `file` is not a
    /// module of the prelude, or has no such function.
    pub(super) fn prelude_func(&self, file: File, name: &str) -> Result<Option<FuncId>, Error> {
        self.prelude_copy(file, name, (Vec::new(), Vec::new()))
    }

    /// The copy of the function `name` of the module of the prelude in
    /// `file` whose type variables have the reps of `types`, and whose
    /// parameters of the type `Op` have the operators of `ops`, as
    /// [`Self::prelude_func`] gives it.
    fn prelude_copy(
        &self,
        file: File,
        name: &str,
        (types, ops): CopyArgs,
    ) -> Result<Option<FuncId>, Error> {
        let Some(unit) = self.prelude.iter().find(|unit| unit.file == file) else {
            return Ok(None);
        };
        let Some((name, def)) = unit.defs.get_key_value(name) else {
            return Ok(None);
        };
        let reps = types.iter().map(|(_, arg)| arg.clone()).collect();
        let codes = ops.iter().map(|(_, op)| *op).collect();
        let (key, def) = ((file, *name, reps, codes), *def);
        if let Some(func) = self.prelude_funcs.borrow().get(&key) {
            return Ok(Some(*func));
        }
        let signature = self.in_context(unit, types.clone(), ops.clone(), || {
            self.signature(def, None)
        });
        let (id, params, ret) = self.mark_prelude_error(signature)?;
        let sig = prelude_sig_of(unit, def, (params, ret), (types, ops));
        // Each copy of a generic function is a function of its own, which
        // no id of the checker names, and so is each copy for an operator.
        let func = if def.type_params.is_some() || !sig.ops.is_empty() {
            self.funcs.borrow_mut().add_generated(sig, true)
        } else {
            self.funcs.borrow_mut().add(id, sig)
        };
        self.prelude_funcs.borrow_mut().insert(key, func);
        // The body comes now, so the call knows whether the function may
        // raise. A call of the function in its own body takes that it may.
        let raises = self.raises.replace(false);
        let lowered = self.away(|| self.func(func));
        let raises = self.raises.replace(raises);
        if let Some(flag) = self.funcs.borrow_mut().raises.get_mut(func.index()) {
            *flag = raises;
        }
        self.lowered
            .borrow_mut()
            .insert(func.index(), self.mark_prelude_error(lowered)?);
        Ok(Some(func))
    }

    /// The signature of the function `name` of the module `module` of the
    /// prelude for its copies with a parameter for each item of `*args`,
    /// which the module does not get by it. The rep of `*args` is uniform.
    pub(super) fn prelude_sig(&self, module: &str, name: &str) -> Result<Sig<'a, 'db>, Error> {
        let unit = self.prelude_unit(module).expect("a module of the prelude");
        let (name, def) = unit
            .defs
            .get_key_value(name)
            .expect("a function of the prelude");
        let key = (unit.file, *name);
        if let Some(sig) = self.prelude_sigs.borrow().get(&key) {
            return Ok(sig.clone());
        }
        let signature = self.in_context(unit, Vec::new(), Vec::new(), || {
            self.signature_of(def, None, false)
        });
        let (_, params, ret) = self.mark_prelude_error(signature)?;
        let sig = prelude_sig_of(unit, def, (params, ret), (Vec::new(), Vec::new()));
        self.prelude_sigs.borrow_mut().insert(key, sig.clone());
        Ok(sig)
    }

    /// `result`, the lowering of code of the prelude that the program asked
    /// for. An error in it is marked for [`Self::at_node`].
    pub(super) fn mark_prelude_error<T>(&self, mut result: Result<T, Error>) -> Result<T, Error> {
        if let Err(Error::Unsupported(error)) = &mut result
            && !self.in_prelude()
        {
            error.in_prelude = true;
        }
        result
    }

    /// `result`, the lowering of `node`, with an error of the prelude that
    /// [`Self::mark_prelude_error`] marked at the range of `node`, which is in
    /// the file of the program.
    pub(super) fn at_node<T>(
        &self,
        node: &impl Ranged,
        result: Result<T, Error>,
    ) -> Result<T, Error> {
        if self.in_prelude() {
            return result;
        }
        self.unit.get().at_range(node.range(), result)
    }

    /// `call`, a call of `i64`, as a machine integer of `rep`.
    fn machine_of_int(&self, call: &ast::ExprCall, rep: Rep) -> Result<Expr, Error> {
        let arg = one_arg(call, "this call")?;
        let bits = rep.machine_bits().expect("a machine integer");
        if let Some(value) = machine_literal(arg, bits) {
            return value
                .map(|value| Expr::MachineConst { value, rep })
                .ok_or_else(|| unsupported(arg, "a literal outside the range of this type"));
        }
        let value = self.expr(arg)?;
        if value.rep() != Rep::Int {
            return Err(unsupported(
                arg,
                "a machine integer of a value of this type",
            ));
        }
        Ok(Expr::MachineOfInt {
            value: Box::new(value),
            rep,
        })
    }

    /// The site of the call of `func` at `node`, and `None` when the call
    /// raises nothing.
    pub(super) fn call_site(&self, func: FuncId, node: &impl Ranged) -> Option<Site> {
        let raises = self.funcs.borrow().raises.get(func.index()).copied();
        raises.unwrap_or(true).then(|| self.site(node.range()))
    }

    /// The function of the prelude that `def` names, as [`Self::prelude_func`]
    /// gives it.
    pub(super) fn prelude_def(&self, def: &DefId) -> Result<Option<FuncId>, Error> {
        self.prelude_func(def.file, &def.name)
    }

    /// The instruction of `name`, a function of the stub of the intrinsics,
    /// for `call`.
    pub(super) fn intrinsic(&self, call: &ast::ExprCall, name: &str) -> Result<Expr, Error> {
        // A literal of `i64` may not fit in an `int`, so it does not go
        // through `expr`.
        match name {
            "i64" => return self.machine_of_int(call, Rep::I64),
            "i32" => return self.machine_of_int(call, Rep::I32),
            _ => {}
        }
        let mut args = call
            .arguments
            .args
            .iter()
            .map(|arg| self.expr(arg))
            .collect::<Result<Vec<_>, _>>()?
            .into_iter();
        let mut arg = || args.next().map(Box::new);
        let lowered = match name {
            "builder_new" => arg().map(|len| Expr::StrNew {
                len,
                site: self.site(call.range()),
            }),
            "builder_done" => arg().map(|builder| *builder),
            "args_bytes" => {
                self.wasi.set(Wasi {
                    args: true,
                    ..self.wasi.get()
                });
                Some(Expr::ArgsBytes)
            }
            "read_stdin_bytes" => {
                self.wasi.set(Wasi {
                    stdin: true,
                    ..self.wasi.get()
                });
                Some(Expr::ReadStdin(self.site(call.range())))
            }
            "memory_byte" => arg().map(Expr::MemoryByte),
            "natural_power" => arg().zip(arg()).map(|(base, exp)| Expr::IntPow {
                base,
                exp,
                site: self.site(call.range()),
            }),
            "mul_mod" => {
                let (a, b, m) = (arg(), arg(), arg());
                a.zip(b).zip(m).map(|((a, b), m)| Expr::MulMod { a, b, m })
            }
            "fma" => {
                let (x, y, z) = (arg(), arg(), arg());
                x.zip(y).zip(z).map(|((x, y), z)| Expr::Fma {
                    x,
                    y,
                    z,
                    site: None,
                })
            }
            "sqrt" => arg().map(|operand| Expr::FloatSqrt {
                operand,
                site: self.site(call.range()),
            }),
            "code_point" => arg()
                .zip(arg())
                .map(|(value, index)| Expr::CodePoint { value, index }),
            _ if let Some(case) = Case::of(name) => {
                arg().zip(arg()).map(|(operand, index)| Expr::CaseAt {
                    case,
                    operand,
                    index,
                })
            }
            _ if let Some(set) = CodePointSet::of(name) => {
                arg().map(|operand| Expr::CodePointIs { set, operand })
            }
            "write_err" => arg().map(Expr::WriteErr),
            "write" => arg().map(|value| Expr::Write {
                value,
                site: self.site(call.range()),
            }),
            "flush" => Some(Expr::Flush(self.site(call.range()))),
            "decimal_value" => arg().map(Expr::DecimalValue),
            "parse_float" => arg().map(Expr::ParseFloat),
            "float_digits" => {
                let (value, mode, n) = (arg(), arg(), arg());
                value
                    .zip(mode)
                    .zip(n)
                    .map(|((value, mode), n)| Expr::FloatDigits { value, mode, n })
            }
            "type_name" => {
                let node = call
                    .arguments
                    .args
                    .first()
                    .expect("type_name has an argument");
                let value = arg().expect("type_name has an argument");
                return self.type_name(*value, node, Site::NONE);
            }
            "traceback_name" => {
                let node = (call.arguments.args.first()).expect("an exception");
                let value = arg().expect("an exception");
                return self.class_test(Leaf::Traceback, *value, node, Site::NONE);
            }
            "number_by" => {
                let value = *arg().expect("a value");
                let names: &[&str] = match arg().as_deref() {
                    Some(Expr::Int(0)) => &["__index__"],
                    Some(Expr::Int(1)) => &["__int__", "__index__"],
                    Some(Expr::Int(2)) => &["__float__", "__index__"],
                    _ => return Err(unsupported(call, "this call of an intrinsic")),
                };
                let node = call.arguments.args.first().expect("a value");
                return self.number_by(call, value, node, names);
            }
            "kind_of" => arg().map(|value| self.kind_of(*value)),
            "special" | "reflected" | "inplace" | "reflected_first" | "object_eq"
            | "same_class" => {
                let x = *arg().expect("an object");
                let op = (name != "same_class")
                    .then(|| Op::of_expr(arg().as_deref()).expect("an operator of a copy"));
                let y = *arg().expect("an operand");
                let intrinsic = OperatorIntrinsic::of(name, op);
                let shape = |at: usize| {
                    let node = call.arguments.args.get(at);
                    node.and_then(|node| expr_shape(self.model(), node))
                };
                let shapes = [shape(0), shape(call.arguments.args.len() - 1)];
                let reps = [x.rep(), y.rep()];
                let classes = move |this: &Self| {
                    let [left, right] = shapes.clone();
                    let lefts = this.classes_of(reps[0], || left);
                    (lefts, this.classes_of(reps[1], || right))
                };
                let found = self.reading_classes(|| classes(self));
                let range = call.range();
                if !found.1 {
                    let (xs, ys) = found.0;
                    return self.operator_intrinsic(intrinsic, range, (x, xs), (y, ys));
                }
                let site = self.site(range);
                let reps = reps.map(arg_rep);
                return self.late_call(
                    &range,
                    (vec![x, y], intrinsic.ret(), site),
                    found,
                    classes,
                    move |this, classes| this.operator_code(intrinsic, range, reps, classes),
                );
            }
            "op_symbol" | "inplace_symbol" => Op::of_expr(arg().as_deref())
                .and_then(|op| match name {
                    "op_symbol" => Some(op.symbol()),
                    _ => op.inplace_symbol(),
                })
                .map(Expr::Str),
            "as_bool" => arg().map(|value| self.as_rep(*value, Rep::Bool)),
            "as_int" => arg().map(|value| self.as_rep(*value, Rep::Int)),
            "as_float" => arg().map(|value| self.as_rep(*value, Rep::Float)),
            "as_str" => arg().map(|value| self.as_rep(*value, Rep::Str)),
            "arg_str" => {
                let value = arg().expect("arg_str has an argument");
                return Ok(self.arg_str(call, *value));
            }
            "hash_of" => {
                let arg = arg().expect("hash_of has an argument");
                return self.hash_value(call, *arg, Site::NONE);
            }
            "exact" => {
                let class = arg().and_then(|x| x.rep().class());
                return Ok(self.exact_of(
                    class.expect("exact of an object"),
                    *arg().expect("exact has two arguments"),
                ));
            }
            "new_member" => {
                let (like, name, value) = (arg(), arg(), arg());
                like.zip(name).zip(value).map(|((like, name), value)| {
                    let args = vec![
                        self.coerce(*like, Rep::Uniform)
                            .expect("a member as a uniform value"),
                        self.coerce(*name, Rep::StrOrNone).expect("a str or None"),
                        *value,
                    ];
                    generated_call(
                        self.new_member(),
                        args,
                        Rep::Uniform,
                        self.site(call.range()),
                    )
                })
            }
            "class_id" => arg().map(|value| {
                let value = self.coerce(*value, Rep::Uniform).expect("a uniform value");
                Expr::ClassIdOf(Box::new(value))
            }),
            "identity" => arg().map(|value| {
                let object = match value.rep() {
                    Rep::Object(_) => *value,
                    _ => self.coerce(*value, Rep::Uniform).expect("a uniform value"),
                };
                self.identity(object, Site::NONE)
            }),
            "is_int_member" => arg().map(|value| {
                let value = self.coerce(*value, Rep::Uniform).expect("a uniform value");
                match self.classes.borrow().int_member {
                    Some(class) => Expr::IsInstance {
                        value: Box::new(value),
                        rep: Some(Rep::Object(class)),
                        check: None,
                    },
                    None => Expr::after(value, Expr::Bool(false)),
                }
            }),
            "member_repr" => arg().map(|value| {
                generated_call(
                    self.str_test(StrTest::Repr),
                    vec![*value],
                    Rep::StrOrNone,
                    Site::NONE,
                )
            }),
            "in_repr" => arg().map(Expr::InRepr),
            "during_repr" => arg()
                .zip(arg())
                .map(|(object, value)| Expr::DuringRepr { object, value }),
            "i64_int" | "i32_int" => arg().map(|value| Expr::MachineInt {
                value,
                site: self.site(call.range()),
            }),
            "i64_shr_u" => {
                let (value, count) = arg().zip(arg()).expect("a shift has two arguments");
                return machine(call, MachineOp::ShrU, *value, *count);
            }
            "i32_lt_u" => {
                let (left, right) = arg().zip(arg()).expect("a comparison has two arguments");
                return machine(call, MachineOp::LtU, *left, *right);
            }
            "i64_rotl" => {
                let (value, count) = arg().zip(arg()).expect("a rotation has two arguments");
                return machine(call, MachineOp::Rotl, *value, *count);
            }
            "plain" => arg().map(Expr::Plain),
            "unset" => self
                .rep_of(expr_shape(self.model(), call))
                .map(|rep| self.unset(rep)),
            "widen" => {
                let value = arg().expect("widen has an argument");
                let rep = self.rep_of(expr_shape(self.model(), call));
                return rep
                    .and_then(|rep| self.coerce(*value, rep))
                    .ok_or_else(|| unsupported(call, "a value of this type"));
            }
            "stop" => arg().map(|text| Expr::Stop {
                text,
                site: self.site(call.range()),
            }),
            "array_get" => arg().zip(arg()).and_then(|(array, index)| {
                let rep = self.array_arg(array.rep().array()?).rep;
                Some(Expr::Item { array, index, rep })
            }),
            "array_new" => {
                let array = self.annotated_array(call)?;
                // No code writes an item of an array of no items, so each
                // one may be the same array.
                arg().map(|len| match *len {
                    Expr::Int(0) => Expr::Array {
                        array,
                        items: Vec::new(),
                    },
                    _ => Expr::ArrayNew {
                        array,
                        len,
                        site: self.site(call.range()),
                    },
                })
            }
            "array_clear" => {
                let (array, start, count) = (arg(), arg(), arg());
                array
                    .zip(start)
                    .zip(count)
                    .map(|((array, start), count)| Expr::ArrayClear {
                        array,
                        start,
                        count,
                    })
            }
            // A value of a rep without a reference stands for an object
            // that the program can only compare with `==`.
            "same" => arg().zip(arg()).map(|(a, b)| match a.rep() {
                Rep::Object(_) | Rep::ObjectOrNone(_) | Rep::Array(_) | Rep::Uniform => {
                    Expr::Is(a, b)
                }
                _ => Expr::Bool(false),
            }),
            "array_len" => arg().map(Expr::ArrayLen),
            // The value takes the rep of the items of the array.
            "array_set" => {
                let (array, index, value) = (arg(), arg(), arg());
                array
                    .zip(index)
                    .zip(value)
                    .and_then(|((array, index), value)| {
                        let item = self.array_arg(array.rep().array()?).rep;
                        Some(Expr::SetItem {
                            array,
                            index,
                            value: Box::new(self.coerce(*value, item)?),
                        })
                    })
            }
            "array_copy" => {
                let (dst, at, src, start, count) = (arg(), arg(), arg(), arg(), arg());
                dst.zip(at).zip(src.zip(start)).zip(count).map(
                    |(((dst, at), (src, start)), count)| Expr::CopyItems {
                        dst,
                        at,
                        src,
                        start,
                        count,
                    },
                )
            }
            "captured_output" => Some(Expr::Captured),
            "captured_exception" => Some(Expr::CapturedException),
            _ => None,
        };
        lowered.ok_or_else(|| unsupported(call, "this call of an intrinsic"))
    }

    /// The type of the array of `call`, a call of an intrinsic that gives a
    /// new array, which the annotation of its target gives.
    fn annotated_array(&self, call: &ast::ExprCall) -> Result<ArrayId, Error> {
        let annotated = self.annotation.get();
        let file = self.unit.get().file;
        match annotated.filter(|(at, range, _)| *at == file && *range == call.range()) {
            Some((_, _, Rep::Array(array))) => Ok(array),
            _ => Err(unsupported(call, "an array without an annotation")),
        }
    }

    /// The value of the function `name` of the module of the prelude that
    /// the lowering is in, and `None` when the module has no such function
    /// without type variables and defaults.
    pub(super) fn prelude_def_value(&self, name: &str) -> Result<Option<Expr>, Error> {
        let func = self.prelude_plain_func(self.unit.get(), name)?;
        Ok(func.map(|func| self.value_of(func)))
    }

    /// The function `name` of `unit`, a module of the prelude, and `None`
    /// when the module has no such function without type variables and
    /// defaults.
    pub(super) fn prelude_plain_func(
        &self,
        unit: &Unit<'a, 'db>,
        name: &str,
    ) -> Result<Option<FuncId>, Error> {
        let plain = unit.defs.get(name).is_some_and(|def| {
            def.type_params.is_none() && params_of(def).all(|param| param.default().is_none())
        });
        if !plain {
            return Ok(None);
        }
        self.prelude_func(unit.file, name)
    }

    /// Returns `true` if the lowering is in the code of the prelude,
    /// `false` in the code of the program.
    pub(super) fn in_prelude(&self) -> bool {
        self.unit.get().prelude().is_some()
    }
}

/// The rep of each type variable of `names` for a call with arguments of
/// `args` of a function whose parameters have the declared types `params`.
/// `item` gives the rep of the items of a type of array, and `func` the
/// parameters and the result of a type of function. A variable inside
/// `list[...]`, `Array[...]` or `Callable[...]` takes the rep of the
/// argument, since a list of one type holds no item of another, and a bare variable takes
/// the argument as a value of that rep. A variable that only bare
/// parameters have takes the rep of their argument, unless it is uniform,
/// whose classes the call does not know, or `None`, which no parameter
/// holds. `None` when a variable gets no rep or two.
/// The reps of the primitive types, in the order that tells them apart in a
/// uniform value. A `bool` is an `int` too, so its test comes first.
pub(super) const PRIMITIVES: [Rep; 4] = [Rep::Bool, Rep::Int, Rep::Float, Rep::Str];

/// One test of a uniform `value` for each type of `PRIMITIVES`, in that
/// order, which runs the statements that `then` gives for the type.
pub(super) fn primitive_tests(
    value: impl Fn() -> Expr,
    mut then: impl FnMut(Rep) -> Vec<Stmt>,
) -> Vec<Stmt> {
    PRIMITIVES
        .into_iter()
        .map(|primitive| if_rep(value(), primitive, then(primitive)))
        .collect()
}

/// The statement that runs `then` when `value`, a uniform value, is a value
/// of `rep`.
pub(super) fn if_rep(value: Expr, rep: Rep, then: Vec<Stmt>) -> Stmt {
    Stmt::If {
        cond: Expr::IsInstance {
            value: Box::new(value),
            rep: Some(rep),
            check: None,
        },
        then,
        else_: Vec::new(),
    }
}

/// The arguments of `call` in the order of the source.
pub(super) fn arg_values(call: &ast::ExprCall) -> Vec<&ast::Expr> {
    (call.arguments.iter_source_order())
        .map(|arg| arg.value())
        .collect()
}

/// Returns `true` if a value of `rep`, a builtin type, has no attribute
/// `name`, `false` otherwise.
fn lacks_method(rep: Rep, name: &str) -> bool {
    let attributes = match rep {
        Rep::Bool => names::BOOL_ATTRIBUTES,
        Rep::Int => names::INT_ATTRIBUTES,
        Rep::Float => names::FLOAT_ATTRIBUTES,
        Rep::Str => names::STR_ATTRIBUTES,
        _ => return false,
    };
    !attributes.contains(&name)
}

/// The name of the type of a primitive `rep`.
fn primitive_name(rep: Rep) -> &'static str {
    match rep {
        Rep::Bool => "bool",
        Rep::Int => "int",
        Rep::Float => "float",
        Rep::Str => "str",
        _ => unreachable!("a primitive rep"),
    }
}

/// The kind of a primitive `rep` that `kind_of` of the intrinsics gives.
fn primitive_kind(rep: Rep) -> i32 {
    match rep {
        Rep::Bool => 1,
        Rep::Int => 2,
        Rep::Float => 3,
        Rep::Str => 4,
        _ => unreachable!("a primitive rep"),
    }
}

fn type_map(
    names: &[String],
    params: &[Shape],
    args: &[Rep],
    item: impl Fn(ArrayId) -> TypeArg,
    copy: impl Fn(ClassId, Option<&CheckerClass>) -> Option<Vec<TypeArg>>,
) -> Option<Vec<(String, TypeArg)>> {
    let mut found: Vec<Option<TypeArg>> = names.iter().map(|_| None).collect();
    let mut bind = |name: &str, arg: TypeArg| -> Option<()> {
        let Some(slot) = names
            .iter()
            .position(|var| var == name)
            .and_then(|i| found.get_mut(i))
        else {
            return Some(());
        };
        match slot {
            Some(bound) if *bound != arg => None,
            _ => {
                *slot = Some(arg);
                Some(())
            }
        }
    };
    for (shape, rep) in params.iter().zip(args) {
        let (mut shape, mut rep) = (shape, *rep);
        // An object, or an object or `None`, is an object for `List[T] |
        // None`.
        if let (Shape::Union(shapes), Rep::Object(class) | Rep::ObjectOrNone(class)) = (shape, rep)
            && let [member] = &shapes
                .iter()
                .filter(|shape| !matches!(shape, Shape::None))
                .collect::<Vec<_>>()[..]
        {
            (shape, rep) = (member, Rep::Object(class));
        }
        // A parameter and the result of a function are uniform values, and
        // the function converts to the type of the copy.
        if let (Shape::Callable(shapes, ret, _), Rep::Func(_)) = (shape, rep) {
            for shape in shapes.iter().chain([&**ret]) {
                if let Shape::TypeVar(var) = shape {
                    bind(&var.name, TypeArg { rep: Rep::Uniform })?;
                }
            }
            continue;
        }
        // The item of a list or of an array, what each type variable of a
        // copy of a class of the prelude stands for, and the same inside
        // each of them.
        let mut inner = vec![(shape, rep)];
        while let Some((shape, rep)) = inner.pop() {
            for (shape, arg) in type_args(shape, rep, &item, &copy) {
                if let Shape::TypeVar(var) = shape {
                    bind(&var.name, arg.clone())?;
                }
                inner.push((shape, arg.rep));
            }
        }
    }
    // A type variable that no array binds stands for a uniform value.
    let uniform = TypeArg { rep: Rep::Uniform };
    Some(
        names
            .iter()
            .zip(found)
            .map(|(name, arg)| (name.clone(), arg.unwrap_or_else(|| uniform.clone())))
            .collect(),
    )
}

impl Lowering<'_, '_> {
    /// The class among `class` and its bases that copies `of`, a class of
    /// the prelude, so a parameter of `Iter[T]` finds `T` in an iterator
    /// that extends `Iter`. `class` itself for `None`, or when no class of
    /// the chain copies `of`.
    fn copy_as(&self, class: ClassId, of: Option<&CheckerClass>) -> ClassId {
        let Some(of) = of else {
            return class;
        };
        let classes = self.classes.borrow();
        classes
            .chain(class)
            .find(|base| {
                self.copy_file(*base) == Some(of.file) && classes.get(*base).name() == of.name
            })
            .unwrap_or(class)
    }

    /// `value` as an argument of a parameter of `rep` of a function of the
    /// prelude, whose declared type is `shape`, and `None` when the parameter
    /// does not take it. A parameter of `int`, or of a union with `int`, takes
    /// a `bool` as the `int` it is, because the prelude reads the union as an
    /// `int` after a test. A parameter of a type variable takes it as an `int`
    /// only when the variable is `int`, so a list of `bool`s keeps its items.
    /// Any other parameter keeps the `bool`. A parameter of a number does
    /// not take a value of a protocol, which the compiler does not convert
    /// there. `node` is the call.
    fn prelude_arg(
        &self,
        value: Expr,
        (rep, shape): (Rep, &Shape),
        kind: ArgKind,
        node: &impl Ranged,
    ) -> Option<Expr> {
        if kind == ArgKind::Protocol && has_number_member(shape) {
            return None;
        }
        let as_int = match shape {
            Shape::TypeVar(_) => rep == Rep::Int,
            _ => rep == Rep::Int || rep == Rep::Uniform && has_number_member(shape),
        };
        match value.rep() {
            Rep::Bool if as_int => self.coerce(Expr::BoolAsInt(Box::new(value)), rep),
            _ => self.int_arg(value, (rep, takes_int(shape)), kind == ArgKind::Int, node),
        }
    }

    /// The [`ArgKind`] of `arg`, an argument of a function of the prelude.
    fn arg_kind(&self, arg: &ast::Expr) -> ArgKind {
        if self.is_int_only(arg) {
            ArgKind::Int
        } else if self.protocol_of(arg).is_some() {
            ArgKind::Protocol
        } else {
            ArgKind::Other
        }
    }
}

/// What a call of the prelude knows of an argument, for
/// [`Lowering::prelude_arg`].
#[derive(Clone, Copy, PartialEq, Eq)]
enum ArgKind {
    /// The checker gives the argument the type `int`, `bool` or their union.
    Int,
    /// A value of a protocol of the program.
    Protocol,
    Other,
}

/// Returns `true` if `shape`, the declared type of a parameter of the
/// prelude, is `int` or `float`, alone or in a union, `false` otherwise.
fn has_number_member(shape: &Shape) -> bool {
    match shape {
        Shape::Int | Shape::Float => true,
        Shape::Union(shapes) => shapes.iter().any(has_number_member),
        _ => false,
    }
}

/// Returns `true` if `shape`, the declared type of a parameter of the
/// prelude, is `int` or a union of `int` with `bool` or `None`, `false`
/// otherwise.
fn takes_int(shape: &Shape) -> bool {
    match shape {
        Shape::Int => true,
        Shape::Union(shapes) => {
            shapes.contains(&Shape::Int)
                && (shapes.iter())
                    .all(|shape| matches!(shape, Shape::Int | Shape::Bool | Shape::None))
        }
        _ => false,
    }
}

/// How a call fills each parameter of `def`, a function or a method of the
/// prelude. A parameter with a default takes the literal of the default.
pub(super) fn prelude_fills(def: &ast::StmtFunctionDef) -> Vec<Fill> {
    (params_of(def).enumerate())
        .map(|(index, param)| match (param.kind, param.default()) {
            (ParamKind::Args, _) => Fill::Rest,
            (ParamKind::Kwargs, _) => Fill::Keywords,
            (_, Some(_)) => Fill::Literal(index),
            (_, None) => Fill::Required,
        })
        .collect()
}

/// The signature of `def`, a function of `unit` of the prelude, with
/// `params` and `ret`, for the reps of the type variables and the operators
/// of `types` and `ops`.
fn prelude_sig_of<'a, 'db>(
    unit: &'a Unit<'a, 'db>,
    def: &'a ast::StmtFunctionDef,
    (params, ret): (Vec<Rep>, Rep),
    (types, ops): CopyArgs,
) -> Sig<'a, 'db> {
    let fills = prelude_fills(def);
    Sig {
        types,
        ops,
        ..Sig::new(unit, Some(def), (params, fills, ret))
    }
}

/// The value of `default`, the default of a parameter of the prelude, which
/// is a literal so that the call can give it in place of the `def`.
pub(super) fn literal(default: &ast::Expr) -> Option<Expr> {
    match default {
        ast::Expr::NoneLiteral(_) => Some(Expr::None),
        ast::Expr::BooleanLiteral(value) => Some(Expr::Bool(value.value)),
        ast::Expr::StringLiteral(value) => Some(Expr::Str(value.value.to_str().to_owned())),
        ast::Expr::NumberLiteral(ast::ExprNumberLiteral {
            value: ast::Number::Int(value),
            ..
        }) => value.as_i32().map(Expr::Int),
        ast::Expr::UnaryOp(ast::ExprUnaryOp {
            op: ast::UnaryOp::USub,
            operand,
            ..
        }) => match literal(operand)? {
            Expr::Int(value) => Some(Expr::Int(-value)),
            _ => None,
        },
        _ => None,
    }
}

/// The module of the prelude with the method `name` of the builtin type
/// `class`. The module `str` of the prelude defines each method of `str`
/// that it has under the name of the method, among other functions, but for
/// `translate`, which has a module of its own, and the modules `int` and
/// `float` each method of their type. A `bool` takes the methods of `int`.
pub(super) fn builtin_module(class: &str, name: &str) -> Option<&'static str> {
    let public = |attributes: &[&str]| !name.starts_with('_') && attributes.contains(&name);
    match class {
        "str" if name == "translate" => Some("translate"),
        "str" if public(names::STR_ATTRIBUTES) => Some("str"),
        "int" | "bool" if public(names::INT_ATTRIBUTES) => Some("int"),
        "float" if public(names::FLOAT_ATTRIBUTES) => Some("float"),
        _ => None,
    }
}

/// Each type argument of a parameter of `shape`, with what it stands for
/// in an argument of `rep`. The items of an array take the type of the
/// items of the argument, and a list or a copy of a generic class of the
/// prelude, which `copy` gives, takes what its type variables stand for.
fn type_args(
    shape: &Shape,
    rep: Rep,
    item: impl Fn(ArrayId) -> TypeArg,
    copy: impl Fn(ClassId, Option<&CheckerClass>) -> Option<Vec<TypeArg>>,
) -> Vec<(&Shape, TypeArg)> {
    match (shape, rep) {
        (Shape::List(inner), Rep::Object(class) | Rep::ObjectOrNone(class)) => {
            match copy(class, None).as_deref() {
                Some([arg]) => vec![(&**inner, arg.clone())],
                _ => Vec::new(),
            }
        }
        (Shape::Instance(_, args), Rep::Array(array)) if args.len() == 1 => {
            args.iter().map(|inner| (inner, item(array))).collect()
        }
        (Shape::Instance(of, shapes), Rep::Object(class) | Rep::ObjectOrNone(class)) => {
            match copy(class, Some(of)) {
                Some(args) if args.len() == shapes.len() => shapes.iter().zip(args).collect(),
                _ => Vec::new(),
            }
        }
        _ => Vec::new(),
    }
}

/// An intrinsic of the prelude that takes two operands and looks at their
/// classes.
#[derive(Clone, Copy)]
enum OperatorIntrinsic {
    /// `special`, `reflected` and `inplace`, the method of the operator of
    /// a side.
    Special(Op, Side),
    ReflectedFirst(Op),
    ObjectEq(Op),
    SameClass,
}

impl OperatorIntrinsic {
    /// The intrinsic `name`, one of the names of the variants, of the
    /// operator `op`, which only `same_class` lacks.
    fn of(name: &str, op: Option<Op>) -> Self {
        match (name, op) {
            ("special", Some(op)) => Self::Special(op, Side::Direct),
            ("reflected", Some(op)) => Self::Special(op, Side::Reflected),
            ("inplace", Some(op)) => Self::Special(op, Side::Inplace),
            ("reflected_first", Some(op)) => Self::ReflectedFirst(op),
            ("object_eq", Some(op)) => Self::ObjectEq(op),
            _ => Self::SameClass,
        }
    }

    /// The rep of the result of the intrinsic.
    fn ret(self) -> Rep {
        match self {
            Self::Special(..) => Rep::Uniform,
            _ => Rep::Bool,
        }
    }
}

/// What a test of the class of a value gives.
#[derive(Clone, Copy)]
enum Leaf {
    /// The name of the class, as `type(x).__name__` gives it.
    Name,
    /// The class as an object of `Type`, as `type(x)` gives it.
    Object,
    /// The name of the class of an exception in the last line of a
    /// traceback.
    Traceback,
}

/// The bits of `arg`, an `int` literal with or without a `-`, as a machine
/// integer of `bits` bits, or `None` when `arg` is not such a literal. The
/// literal goes from -2^(bits-1) to 2^bits - 1, and one above 2^(bits-1) - 1
/// wraps to a negative value. A literal outside the range gives `Some(None)`.
fn machine_literal(arg: &ast::Expr, bits: u32) -> Option<Option<i64>> {
    let (negative, literal) = match arg {
        ast::Expr::UnaryOp(ast::ExprUnaryOp {
            op: ast::UnaryOp::USub,
            operand,
            ..
        }) => (true, &**operand),
        _ => (false, arg),
    };
    let ast::Expr::NumberLiteral(ast::ExprNumberLiteral {
        value: ast::Number::Int(int),
        ..
    }) = literal
    else {
        return None;
    };
    let Some(magnitude) = int.as_u64().map(i128::from) else {
        return Some(None);
    };
    let limit = if negative {
        1 << (bits - 1)
    } else {
        (1 << bits) - 1
    };
    if magnitude > limit {
        return Some(None);
    }
    let value = if negative { -magnitude } else { magnitude };
    let shift = 128 - bits;
    Some(Some(
        i64::try_from((value << shift) >> shift).expect("the value fits in its bits"),
    ))
}

#[cfg(test)]
mod tests {
    use super::super::shapes::{Shape, TypeVarShape};
    use engine::check::check_source;
    use engine::{Backend, Level};
    use indoc::indoc;

    use super::machine_literal;
    use crate::ir::{ClassId, Rep};
    use crate::lower::TypeArg;

    fn literal(source: &str) -> Option<Option<i64>> {
        let expr = ruff_python_parser::parse_expression(source).expect("an expression");
        machine_literal(expr.expr(), 64)
    }

    #[test]
    fn a_literal_of_i64_wraps_above_the_signed_range() {
        assert_eq!(literal("5"), Some(Some(5)));
        assert_eq!(literal("-1"), Some(Some(-1)));
        assert_eq!(literal("0xFFFFFFFFFFFFFFFF"), Some(Some(-1)));
        assert_eq!(literal("0x8000000000000000"), Some(Some(i64::MIN)));
        assert_eq!(literal("-0x8000000000000000"), Some(Some(i64::MIN)));
        assert_eq!(literal("-0x8000000000000001"), Some(None));
        assert_eq!(literal("0x10000000000000000"), Some(None));
        assert_eq!(literal("x"), None);
        assert_eq!(literal("-x"), None);
    }

    /// The program of `source`.
    fn program(source: &str) -> crate::ir::Program {
        let Ok(checked) = check_source(source, Level::Full, Backend::WasmGc) else {
            panic!("the checker rejects the program");
        };
        let main = crate::MainFile {
            file: checked.file,
            path: "test.py",
            dir: "",
        };
        match crate::lower::lower(&checked.db, main, None, crate::Options::default()) {
            Ok(program) => program,
            Err(error) => panic!("{error:?}"),
        }
    }

    /// The number of functions in the program of `source`, beyond the
    /// functions that every program has.
    fn funcs(source: &str) -> usize {
        program(source).funcs.len() - program("").funcs.len()
    }

    /// The number of classes in the program of `source`, beyond the classes
    /// that every program has.
    fn classes(source: &str) -> usize {
        program(source).classes.len() - program("").classes.len()
    }

    /// The reps that [`super::type_map`] gives to `T` for `params` and
    /// `args`, where the list of the class 0 has items of `int`, the list
    /// of the class 1 of `bool`, and the list of the class 2 has lists of
    /// the class 0 as its items.
    fn types_of(params: &[Shape], args: &[Rep]) -> Option<Vec<(String, Rep)>> {
        let items = [Rep::Int, Rep::Bool, list(0)];
        let types = super::type_map(
            &["T".to_owned()],
            params,
            args,
            |_| unreachable!("no array in the test"),
            |class, _| {
                let rep = *items.get(class.index())?;
                Some(vec![TypeArg { rep }])
            },
        )?;
        Some(
            types
                .into_iter()
                .map(|(name, arg)| (name, arg.rep))
                .collect(),
        )
    }

    fn list_of(shape: Shape) -> Shape {
        Shape::List(Box::new(shape))
    }

    /// An object of the class `i` of [`types_of`], a list.
    fn list(i: usize) -> Rep {
        Rep::Object(ClassId::new(i))
    }

    /// The type variable `T`.
    fn type_var() -> Shape {
        Shape::TypeVar(TypeVarShape {
            name: "T".to_owned(),
            file: None,
            upper_bound: Box::new(Shape::Any),
        })
    }

    #[test]
    fn a_type_variable_takes_the_rep_of_the_items_of_a_list() {
        let t = type_var;
        let int = Some(vec![("T".to_owned(), Rep::Int)]);
        assert_eq!(types_of(&[list_of(t()), t()], &[list(0), Rep::Bool]), int);
        assert_eq!(
            types_of(&[list_of(t())], &[list(1)]),
            Some(vec![("T".to_owned(), Rep::Bool)])
        );
        assert_eq!(types_of(&[list_of(list_of(t()))], &[list(2)]), int);
        assert_eq!(
            types_of(&[list_of(t()), list_of(t())], &[list(0), list(1)]),
            None
        );
    }

    #[test]
    fn a_type_variable_that_no_list_has_is_uniform() {
        let t = type_var;
        let uniform = Some(vec![("T".to_owned(), Rep::Uniform)]);
        assert_eq!(types_of(&[Shape::Int], &[Rep::Int]), uniform);
        assert_eq!(types_of(&[t()], &[Rep::Int]), uniform);
        assert_eq!(types_of(&[t(), t()], &[Rep::Int, Rep::Str]), uniform);
        assert_eq!(types_of(&[t()], &[Rep::Uniform]), uniform);
        assert_eq!(types_of(&[t()], &[Rep::None]), uniform);
    }

    #[test]
    fn a_program_has_each_function_of_the_prelude_that_it_reaches_once() {
        // The copy of `print` for one `str`, and then for two `bool`s.
        assert_eq!(funcs("print('oi')\n"), 1);
        assert_eq!(
            funcs("import math\n\nprint(math.isnan(1.0), math.isnan(2.0))\n"),
            2
        );
    }

    #[test]
    fn a_generic_function_of_the_prelude_has_one_copy_for_every_type_of_list() {
        let types = |n| {
            let items = ["1", "'a'", "True"];
            let source: String = items
                .iter()
                .take(n)
                .enumerate()
                .map(|(i, item)| format!("xs{i} = [{item}]\nxs{i}.append({item})\n"))
                .collect();
            funcs(&source)
        };
        assert_eq!(types(2), types(1));
        assert_eq!(types(3), types(1));
    }

    #[test]
    fn a_generic_class_of_the_prelude_has_one_copy_for_every_type() {
        assert_eq!(
            classes(indoc! {"
                def f(a: dict[str, int], b: dict[str, int], c: dict[str, str], d: set[int]) -> None:
                    pass
            "}),
            2
        );
        assert_eq!(
            classes(indoc! {"
                def f(a: dict[str, dict[str, int]], b: dict[str, int]) -> None:
                    pass
            "}),
            1
        );
    }

    #[test]
    fn a_generic_class_of_the_prelude_has_one_copy_for_every_union() {
        assert_eq!(
            classes(indoc! {"
                from dataclasses import dataclass

                @dataclass
                class A:
                    x: int

                @dataclass
                class B:
                    x: int

                def f(a: list[int | str], b: list[int | A], c: list[int | B]) -> None:
                    pass
            "}),
            3
        );
    }

    #[test]
    fn a_method_of_a_copy_comes_with_its_first_call() {
        let len = |params: &str, sum: &str| {
            funcs(&format!("def f({params}) -> int:\n    return {sum}\n"))
        };
        let one = len("a: dict[str, int]", "len(a)");
        assert_eq!(len("a: dict[str, int]", "0"), 1);
        assert_eq!(
            len("a: dict[str, int], b: dict[str, int]", "len(a) + len(b)"),
            one
        );
        let two = len("a: dict[str, int], b: dict[int, int]", "len(a) + len(b)");
        let three = len(
            "a: dict[str, int], b: dict[int, int], c: dict[bool, int]",
            "len(a) + len(b) + len(c)",
        );
        // The first `len` brings the `__len__` of the copy of `Dict` and the
        // slot that calls it, which every type of dict shares, and `length`
        // of `int.py`, which `Raisable.__str__` already brings to every
        // program.
        assert_eq!(one, 3);
        assert_eq!(two, one);
        assert_eq!(three, one);
    }

    #[test]
    fn a_call_of_a_method_of_a_dict_calls_the_method_of_the_copy() {
        assert_eq!(
            funcs(indoc! {"
                def f(d: dict[str, int], e: dict[str, int]) -> None:
                    d.clear()
                    e.clear()
            "}),
            funcs(indoc! {"
                def f(d: dict[str, int], e: dict[str, int]) -> None:
                    d.clear()
            "}),
        );
    }
}

#[cfg(test)]
mod stubs {
    use engine::check::check_source;
    use engine::{Backend, Level};
    use ruff_db::Db as _;
    use ruff_python_ast as ast;

    use crate::cpython::names;

    /// The minor version of Python 3 that the checker and the tests take.
    const MINOR: u32 = 13;

    /// Each method of `class` in the stub of the builtins, or each function
    /// of the module with `None`, with the names of the parameters after
    /// `self` that a keyword argument can name, by place. A parameter that
    /// takes only a position has no name.
    fn stub_functions(class: Option<&str>) -> Vec<(String, Vec<Option<String>>)> {
        let Ok(checked) = check_source("", Level::Full, Backend::WasmGc) else {
            panic!("the checker rejects an empty program");
        };
        let stub = checked
            .db
            .vendored()
            .read_to_string("stdlib/builtins.pyi")
            .expect("the stub of the builtins");
        let module = ruff_python_parser::parse_module(&stub)
            .expect("a stub that parses")
            .into_syntax();
        let body = match class {
            Some(class) => module
                .body
                .iter()
                .find_map(|stmt| match stmt {
                    ast::Stmt::ClassDef(def) if def.name.as_str() == class => Some(&def.body),
                    _ => None,
                })
                .expect("the class in the stub"),
            None => &module.body,
        };
        let mut functions = Vec::new();
        collect(body, usize::from(class.is_some()), &mut functions);
        functions
    }

    /// The functions in `body`, without the first `skip` parameters, with
    /// the branch of each `if` on `sys.version_info` that [`MINOR`] takes.
    fn collect(
        body: &[ast::Stmt],
        skip: usize,
        functions: &mut Vec<(String, Vec<Option<String>>)>,
    ) {
        for stmt in body {
            match stmt {
                ast::Stmt::FunctionDef(def) => {
                    let parameters = &def.parameters;
                    let positional = parameters
                        .posonlyargs
                        .iter()
                        .map(|_| None)
                        .chain(
                            parameters
                                .args
                                .iter()
                                .map(|param| Some(param.name().to_string())),
                        )
                        .skip(skip);
                    functions.push((def.name.to_string(), positional.collect()));
                }
                ast::Stmt::If(stmt) => {
                    let taken = version_test(&stmt.test).is_none_or(|minor| minor <= MINOR);
                    if taken {
                        collect(&stmt.body, skip, functions);
                    } else if let Some(clause) = stmt.elif_else_clauses.first() {
                        collect(&clause.body, skip, functions);
                    }
                }
                _ => {}
            }
        }
    }

    /// The minor version `N` of a test `sys.version_info >= (3, N)`.
    fn version_test(test: &ast::Expr) -> Option<u32> {
        let ast::Expr::Compare(compare) = test else {
            return None;
        };
        let [ast::Expr::Tuple(version)] = compare.comparators() else {
            return None;
        };
        match version.elts.get(1)? {
            ast::Expr::NumberLiteral(ast::ExprNumberLiteral {
                value: ast::Number::Int(minor),
                ..
            }) => minor.as_u64().and_then(|minor| u32::try_from(minor).ok()),
            _ => None,
        }
    }

    /// The parameters after the first `skip` of each function of the module
    /// of the prelude in `file`, by name.
    fn prelude_params(file: &str, skip: usize) -> Vec<(String, Vec<String>)> {
        crate::prelude_body(file)
            .iter()
            .filter_map(|stmt| match stmt {
                ast::Stmt::FunctionDef(def) => Some((
                    def.name.to_string(),
                    def.parameters
                        .iter_non_variadic_params()
                        .skip(skip)
                        .map(|param| param.name().to_string())
                        .collect(),
                )),
                _ => None,
            })
            .collect()
    }

    /// The methods of `class`, or the functions of the module with `None`,
    /// whose prelude function in `file` names a parameter otherwise than
    /// the stub, where a keyword argument can name it.
    fn mismatches(class: Option<&str>, file: &str, methods: &[&str]) -> Vec<String> {
        let prelude = prelude_params(file, usize::from(class.is_some()));
        let mut wrong = Vec::new();
        for (name, stub) in stub_functions(class) {
            if !methods.contains(&name.as_str()) {
                continue;
            }
            let Some((_, ours)) = prelude.iter().find(|(def, _)| *def == name) else {
                continue;
            };
            for (place, param) in stub.iter().enumerate() {
                if let Some(param) = param
                    && ours.get(place) != Some(param)
                {
                    wrong.push(format!(
                        "{name}: {param} at {place}, not {:?}",
                        ours.get(place)
                    ));
                }
            }
        }
        wrong
    }

    #[test]
    fn a_method_of_str_has_the_parameters_of_the_stub() {
        let wrong = mismatches(Some("str"), "str.py", names::STR_ATTRIBUTES);
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn a_method_of_int_and_float_has_the_parameters_of_the_stub() {
        let mut wrong = mismatches(Some("int"), "int.py", names::INT_ATTRIBUTES);
        wrong.extend(mismatches(
            Some("float"),
            "float.py",
            names::FLOAT_ATTRIBUTES,
        ));
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn a_builtin_function_has_the_parameters_of_the_stub() {
        let wrong = mismatches(None, "builtins.py", names::BUILTINS);
        assert!(wrong.is_empty(), "{wrong:#?}");
    }
}

impl<'a, 'db> Lowering<'a, 'db> {
    /// The global `name` that the module of the prelude where the lowering
    /// is assigns, or that it imports from another module of the prelude,
    /// with its rep.
    pub(super) fn prelude_global(&self, name: &str) -> Result<Option<(VarId, Rep)>, Error> {
        let unit = self.unit.get();
        let (unit, name) = match prelude_import(unit.suite, name) {
            Some((module, name)) => match self.prelude_unit(module) {
                Some(unit) => (unit, name),
                None => return Ok(None),
            },
            None => (unit, name),
        };
        if !module_assigns(unit.suite).any(|assigned| assigned == name) {
            return Ok(None);
        }
        self.load_prelude_globals(unit)?;
        let var = unit.names.borrow().vars.get(name).copied();
        Ok(var.map(|var| (var, self.vars.borrow().get(var).rep)))
    }

    /// Declares the globals of `unit`, a module of the prelude, and gives
    /// the function that assigns them its code, once.
    fn load_prelude_globals(&self, unit: &'a Unit<'a, 'db>) -> Result<(), Error> {
        let place = self.prelude_place(unit);
        if self
            .prelude_loads
            .borrow()
            .iter()
            .any(|(other, _)| *other == place)
        {
            return Ok(());
        }
        let func = self.reserve(Vec::new(), Rep::None);
        self.prelude_loads.borrow_mut().push((place, func));
        let load = || {
            let nones = self.declare_bound(&Bindings::of(unit.suite), |_| true)?;
            self.declare_nones(nones)?;
            let mut body = Vec::new();
            for stmt in unit.suite.iter() {
                match stmt {
                    ast::Stmt::ClassDef(def) if is_enum_def(unit.model, def) => {
                        body.extend(self.class_body(def)?);
                    }
                    stmt if is_assignment(stmt) => {
                        body.extend(self.body(std::slice::from_ref(stmt))?);
                    }
                    _ => {}
                }
            }
            Ok(body)
        };
        let body = self.away(|| self.in_unit(unit, load));
        self.define(func, false, self.mark_prelude_error(body)?);
        Ok(())
    }

    /// The index of `unit`, a module of the prelude, in `prelude`.
    fn prelude_place(&self, unit: &Unit<'a, 'db>) -> usize {
        (self.prelude.iter())
            .position(|other| std::ptr::eq(other, unit))
            .expect("a module of the prelude")
    }

    /// The functions of [`Self::load_prelude_globals`], each after the
    /// loads of the modules that its module imports from. A function of a
    /// module reads the global of another module only through such an
    /// import, so a load that calls a function of its module runs after
    /// the globals of that function.
    pub(super) fn ordered_prelude_loads(&self) -> Vec<FuncId> {
        let loads = self.prelude_loads.take();
        let mut ordered = Vec::with_capacity(loads.len());
        let mut seen = HashSet::new();
        for (place, _) in &loads {
            self.order_load(*place, &loads, &mut seen, &mut ordered);
        }
        ordered
    }

    /// Pushes to `ordered` the loads of the modules that the module at
    /// `place` imports from, and then its own load, once each.
    fn order_load(
        &self,
        place: usize,
        loads: &[(usize, FuncId)],
        seen: &mut HashSet<usize>,
        ordered: &mut Vec<FuncId>,
    ) {
        let Some((_, func)) = loads.iter().find(|(other, _)| *other == place) else {
            return;
        };
        if !seen.insert(place) {
            return;
        }
        let unit = self.prelude.get(place).expect("a module of the prelude");
        for (module, _) in imports_from_prelude(unit.suite) {
            if let Some(unit) = self.prelude_unit(module) {
                self.order_load(self.prelude_place(unit), loads, seen, ordered);
            }
        }
        ordered.push(*func);
    }
}

/// The imports of `suite` from a module of the prelude, with the name of
/// the module in the prelude.
fn imports_from_prelude(suite: &[ast::Stmt]) -> impl Iterator<Item = (&str, &ast::StmtImportFrom)> {
    suite.iter().filter_map(|stmt| {
        let ast::Stmt::ImportFrom(import) = stmt else {
            return None;
        };
        let module = import.module.as_ref()?.as_str();
        let module = module.strip_prefix(::prelude::PACKAGE)?.strip_prefix('.')?;
        Some((module, import))
    })
}

/// Returns `true` if `stmt` assigns a global of a module of the prelude,
/// `false` otherwise.
fn is_assignment(stmt: &ast::Stmt) -> bool {
    matches!(
        stmt,
        ast::Stmt::Assign(_) | ast::Stmt::AnnAssign(ast::StmtAnnAssign { value: Some(_), .. })
    )
}

/// The names that the assignments of a module of the prelude bind.
fn module_assigns(suite: &[ast::Stmt]) -> impl Iterator<Item = &str> {
    (suite.iter().filter(|stmt| is_assignment(stmt))).flat_map(|stmt| {
        let targets = match stmt {
            ast::Stmt::Assign(a) => a.targets.as_slice(),
            ast::Stmt::AnnAssign(a) => std::slice::from_ref(&*a.target),
            _ => &[],
        };
        (targets.iter()).filter_map(|target| Some(target.as_name_expr()?.id.as_str()))
    })
}

/// The module of the prelude that an import of `suite` takes `name` from,
/// with the name in that module.
fn prelude_import<'s>(suite: &'s [ast::Stmt], name: &str) -> Option<(&'s str, &'s str)> {
    imports_from_prelude(suite).find_map(|(module, import)| {
        let alias = (import.names.iter())
            .find(|alias| alias.asname.as_ref().unwrap_or(&alias.name).as_str() == name)?;
        Some((module, alias.name.as_str()))
    })
}
