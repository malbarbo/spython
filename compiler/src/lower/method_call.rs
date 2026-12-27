//! The calls of the methods and the reads of the properties of the builtin types,
//! whose code is in the prelude.

use ruff_db::files::File;
use ruff_python_ast as ast;
use ruff_text_size::Ranged;

use super::build::{generated_call, read};
use super::call::{in_place, push_arg};
use super::class::MethodKind;
use super::class_test::primitive_name;
use super::params::{Param, params_of};
use super::prelude::{ArgKind, arg_values, builtin_module, literal};
use super::prelude_class::PreludeClass;
use super::reps::TypeArg;
use super::shapes::{Shape, call_bindings, expr_shape, function_info};
use super::{Lowering, Unit, is_plain, unsupported};
use crate::Error;
use crate::cpython::{Class, names};
use crate::ir::{Binding, ClassId, Expr, Rep, Site, Stmt};

/// A method of a list, a `dict`, a `set` or a view of a `dict` whose calls
/// the compiler lowers itself.
#[derive(Clone, Copy)]
pub(super) enum Special {
    ListExtend,
    DictUpdate,
    FromKeys,
    ViewIsDisjoint,
    SetIterable,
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
        let dict = self.is_copy(class, PreludeClass::Dict);
        match name {
            "extend" if self.is_copy(class, PreludeClass::List) => Some(Special::ListExtend),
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
            let field = classes.get(class).fields.get(index).expect("a field");
            (index, field.shape.clone())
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
