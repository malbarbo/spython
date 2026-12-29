//! The calls of the methods and the reads of the properties of the builtin types,
//! whose code is in the prelude.

use ruff_db::files::File;
use ruff_python_ast as ast;
use ruff_text_size::Ranged;

use super::build::{generated_call, read};
use super::call::named_param;
use super::call_args::CallArgs;
use super::class::MethodKind;
use super::class::attribute::Access;
use super::class_test::{primitive_attributes, primitive_name};
use super::number::before_integer;
use super::params::{Param, params_of};
use super::prelude::{ArgKind, arg_values, builtin_module, literal};
use super::prelude_class::PreludeClass;
use super::reps::TypeArg;
use super::set::SetCall;
use super::shapes::{Shape, call_bindings, expr_shape, function_info};
use super::{Lowering, Place, Unit, is_plain, unsupported};
use crate::Error;
use crate::cpython::{Class, names};
use crate::ir::{Binding, ClassId, Expr, Rep, Site, Stmt};

/// A method of a list, a `dict`, a `set` or a view of a `dict` whose calls
/// the compiler lowers itself.
#[derive(Clone, Copy)]
pub(super) enum LoweredMethod {
    ListExtend,
    DictUpdate,
    FromKeys,
    ViewIsDisjoint,
    SetIterable(SetCall),
}

impl<'a, 'db> Lowering<'a, 'db> {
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
        if let Some(found) = self.class_value_of(&call.func) {
            return self.class_value_call(call, found);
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
                && let Some(file) = self.prelude_file(copy)
            {
                let receiver = self.expr(first)?;
                if let Some(method) = self.lowered_method(copy, name) {
                    return self.lowered_method_call(call, method, (first, receiver), rest);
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
            let value = self.class_call(call, (method, class))?;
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
            let value = self.class_call(call, (method, class))?;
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
        self.method_call_lowered(receiver, call, attr)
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
        self.class_call(call, (method, class))
    }

    /// The method `name` of `class` when the compiler lowers its calls
    /// itself, and `None` otherwise.
    fn lowered_method(&self, class: ClassId, name: &str) -> Option<LoweredMethod> {
        let dict = self.is_prelude_class(class, PreludeClass::Dict);
        match name {
            "extend" if self.is_prelude_class(class, PreludeClass::List) => {
                Some(LoweredMethod::ListExtend)
            }
            "update" if dict => Some(LoweredMethod::DictUpdate),
            "fromkeys" if dict => Some(LoweredMethod::FromKeys),
            "isdisjoint" if self.is_set_view(class) => Some(LoweredMethod::ViewIsDisjoint),
            _ => (self.set_method_call(class, name)).map(LoweredMethod::SetIterable),
        }
    }

    /// The call `call` of `method`, from `lowered_method`, on `receiver`, the value of `node`, with `args`.
    fn lowered_method_call(
        &self,
        call: &ast::ExprCall,
        method: LoweredMethod,
        (node, receiver): (&ast::Expr, Expr),
        args: &[ast::Expr],
    ) -> Result<Expr, Error> {
        match method {
            LoweredMethod::ListExtend => self.list_extend(call, (node, receiver), args),
            LoweredMethod::DictUpdate => self.dict_update(call, receiver, args),
            // `fromkeys` of a `dict` makes a new `dict` of the type of the
            // call.
            LoweredMethod::FromKeys => {
                let dict = self.dict_fromkeys(call)?;
                Ok(Expr::block(vec![Stmt::Expr(receiver)], dict))
            }
            LoweredMethod::ViewIsDisjoint => self.view_isdisjoint(call, (node, receiver), args),
            LoweredMethod::SetIterable(method) => {
                self.set_iterable_method(call, method, receiver, args)
            }
        }
    }

    /// The call `call` of the method `attr` on `receiver`, the value of
    /// `attr.value`. A member of an `Enum` in an `int` or in a `str`, or a
    /// `NamedTuple` in a tuple, runs the method of its class.
    pub(super) fn method_call_lowered(
        &self,
        receiver: Expr,
        call: &ast::ExprCall,
        attr: &ast::ExprAttribute,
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
        let mut classes = match self.fixed_tuple(value.rep()) {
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
            let index = classes.field_index(class, name).expect("a field");
            (index, classes.get(class).field(index).shape.clone())
        };
        if !shape.is_some_and(|shape| self.is_never_callable(shape)) {
            let text = "a call of a field of a NamedTuple with the name of a method of tuple";
            return self.raising(self.limit_unsupported(text, site), Rep::Int);
        }
        let value = self.field_at(object, class, index);
        let args = vec![self.uniform(value)];
        self.prelude_call_exact_at(("sequence", "not_callable"), args, site)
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

    /// [`Self::method_call_lowered`] for a receiver whose class adds no method
    /// that its type does not tell.
    fn plain_method_call(
        &self,
        call: &ast::ExprCall,
        attr: &ast::ExprAttribute,
        receiver: Expr,
    ) -> Result<Expr, Error> {
        let name = attr.attr.as_str();
        // A method or a field of a `NamedTuple` comes before the methods of
        // `tuple`.
        if let Some(class) = self.fixed_tuple(receiver.rep())
            && !self.replaces_tuple_method(class, name)
        {
            // A `NamedTuple` that the conversion takes for a tuple of `class`
            // may have a method or a field of its own.
            let replaced = (self.all_classes()).any(|class| {
                self.is_named_tuple_class(class) && self.replaces_tuple_method(class, name)
            });
            let receiver = match replaced {
                true => receiver,
                false => self.items_only(receiver),
            };
            return self.tuple_method(call, attr, self.not_none(receiver, Access::Read, attr));
        }
        // `sort` takes a key, and its items need an order, which a method
        // of `List` cannot ask of them.
        if name == "sort" && self.list_only(receiver.rep()).is_some() {
            return self.list_sort(
                call,
                self.iterated_shape(&attr.value),
                self.not_none(receiver, Access::Read, attr),
            );
        }
        if let Some(class) = receiver.rep().class()
            && let Some(method) = self.lowered_method(class, name)
        {
            return self.lowered_method_call(
                call,
                method,
                (&attr.value, receiver),
                &call.arguments.args,
            );
        }
        // An exception has no generic method, and its `__init__` takes
        // `*args`, as a method of the program does.
        if let Some(class) = receiver.rep().class()
            && let Some(file) = self.prelude_file(class)
            && !self.is_builtin_exception(class)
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
                expr_shape(self.model(), &*attr.value).and_then(|shape| self.union_types(shape))
        {
            return self.union_method_call(call, attr, receiver, types);
        }
        let class = match receiver.rep() {
            Rep::Str => "str",
            Rep::Int | Rep::Integer | Rep::Bool => "int",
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
            .type_reps(types)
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
            self.raise_builtin(Class::AttributeError, Some(Expr::Str(text)), Site::Caller),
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
        if lacks_method(number.rep(), name) {
            return Err(unsupported(expr, "this attribute"));
        }
        let module = match number.rep() {
            Rep::Float => "float",
            _ => "int",
        };
        self.prelude_call(expr, (module, name), vec![number])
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
        let first = usize::from(receiver.is_some());
        let mut args = CallArgs::new(params.len());
        // The kind of the argument of each parameter.
        let mut kinds = vec![ArgKind::Other; params.len()];
        if let Some(receiver) = receiver {
            args.push(0, receiver);
        }
        for (i, arg) in call.arguments.iter_source_order().enumerate() {
            // A positional parameter of the stubs may have another name in
            // the prelude, and a keyword argument has to find its name.
            let param = match arg {
                ast::ArgOrKeyword::Arg(_) => Some(i + first),
                ast::ArgOrKeyword::Keyword(_) => bindings
                    .get(i)
                    .and_then(|binding| binding.parameter_name.as_deref())
                    .and_then(|bound| named_param(def, bound)),
            };
            let Some(param) = param.filter(|param| args.takes(*param)) else {
                return Err(unsupported(
                    call,
                    &format!("a call of this {what} with these arguments"),
                ));
            };
            let value = match arg.value() {
                value if join && param == 1 => {
                    let items = self.items_expr(value)?;
                    match self.list_or_none(items.rep()) {
                        Some(_) => items,
                        None => {
                            let it =
                                self.iter_twice(value, items, true, self.site(call.range()))?;
                            self.prelude_call(call, ("list", "items_of"), vec![it])?
                        }
                    }
                }
                value => self.expr(value)?,
            };
            args.push(param, value);
            *kinds.get_mut(param).expect("a parameter") = self.arg_kind(arg.value());
        }
        fill_defaults(&params, &mut args, || None).ok_or_else(|| {
            unsupported(call, &format!("a call of this {what} with these arguments"))
        })?;
        let (func, params) = self
            .prelude_for(call, unit, name, &args.reps(), &[])?
            .ok_or_else(|| unsupported(call, &format!("a call of this {what}")))?;
        let args = args.try_map_by_param(|by_param| {
            let count = format!("a call of this {what} with these arguments");
            self.prelude_args(call, (func, &params.0), (by_param, &kinds), &count)
        })?;
        let ret = self.funcs.borrow().get(func).ret;
        Ok(args.call(func, ret, self.call_site(func, call)))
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
        let mut given = CallArgs::new(params.len());
        given.push(0, self.not_none(receiver, Access::Read, attr));
        // The kind of the argument of each parameter.
        let mut kinds = vec![ArgKind::Other; params.len()];
        for (i, arg) in args.iter().enumerate() {
            given.push(i + 1, self.expr(arg)?);
            *kinds.get_mut(i + 1).expect("a parameter") = self.arg_kind(arg);
        }
        for keyword in &call.arguments.keywords {
            let param = (keyword.arg.as_ref())
                .and_then(|name| named_param(method.def, name.as_str()))
                .filter(|param| given.takes(*param))
                .ok_or_else(refused)?;
            given.push(param, self.expr(&keyword.value)?);
            *kinds.get_mut(param).expect("a parameter") = self.arg_kind(&keyword.value);
        }
        // `d.setdefault(key)` gives `None` to a parameter without a default.
        fill_defaults(&params, &mut given, || Some(Expr::None)).ok_or_else(refused)?;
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
        let args = given.try_map_by_param(|by_param| {
            let by_param = self.small_method_args(call, name, by_param, args)?;
            self.prelude_args(
                call,
                (func, &shapes),
                (by_param, &kinds),
                "a call of this method with these arguments",
            )
        })?;
        Ok(args.call(
            func,
            self.funcs.borrow().get(func).ret,
            self.call_site(func, call),
        ))
    }

    /// `given`, the receiver and then the values of `args`, for a call of
    /// the method `name` of a copy of a class of the prelude. The index and
    /// the count of a list and of a tuple become an `int` of 31 bits, as the
    /// ones of `xs[i]` and `xs * n` do, after every argument runs.
    fn small_method_args(
        &self,
        call: &ast::ExprCall,
        name: &str,
        given: Vec<Expr>,
        args: &[ast::Expr],
    ) -> Result<Vec<Expr>, Error> {
        let index = matches!(name, "__getitem__" | "__setitem__" | "__delitem__");
        let count = matches!(name, "__mul__" | "__rmul__" | "__imul__");
        let receiver = given.first().expect("the receiver").rep();
        let small = (index || count)
            && (self.list_only(receiver).is_some() || self.any_tuple_or_none(receiver).is_some());
        let (true, Some(node)) = (small, args.first()) else {
            return Ok(given);
        };
        let mut stmts = Vec::new();
        // The error has the name of the class of a member of an `IntEnum`.
        let held: Vec<(Place, Rep)> = (given.into_iter().enumerate())
            .map(|(i, value)| match i {
                1 => self.hold(&mut stmts, before_integer(value)),
                _ => self.hold(&mut stmts, value),
            })
            .collect();
        let [sequence, number, ..] = held[..] else {
            unreachable!("the receiver and the first argument");
        };
        let small = self.converting(call, || {
            if index {
                return self.small_value(read(number), node, "index");
            }
            let int = before_integer(self.integer_value(read(number), node)?);
            self.small_count(int, (number, sequence), self.site(call.range()))
        })?;
        let mut args: Vec<Expr> = held.into_iter().map(read).collect();
        // The receiver is the first value of the call.
        *args.get_mut(0).expect("the receiver") = Expr::block(stmts, read(sequence));
        *args.get_mut(1).expect("the first argument") = small;
        Ok(args)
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
                    .ok_or_else(|| self.unsupported_type(arg, "an argument of this type"))
            })
            .collect()
    }
}

/// Gives each parameter of `params`, the ones of a function of the prelude,
/// without an argument in `args` its default, or the value of `other` when it
/// has no literal default. `None` when `other` gives none either.
fn fill_defaults(
    params: &[Param],
    args: &mut CallArgs,
    other: impl Fn() -> Option<Expr>,
) -> Option<()> {
    for (i, param) in params.iter().enumerate() {
        if args.takes(i) {
            let default = param.default().and_then(literal);
            args.push(i, default.or_else(&other)?);
        }
    }
    Some(())
}

/// Returns `true` if a value of `rep`, a builtin type, has no attribute
/// `name`, `false` otherwise.
fn lacks_method(rep: Rep, name: &str) -> bool {
    primitive_attributes(rep).is_some_and(|attributes| attributes.binary_search(&name).is_err())
}
