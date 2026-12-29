//! The builtin functions and the types that the program calls by name.

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};

use super::build::{generated_call, read};
use super::call::{named_param, one_arg};
use super::call_args::RestItems;
use super::modules::Known;
use super::number::{Small, number_as_integer};
use super::params::{Sig, bound_params_of};
use super::prelude_class::PreludeClass;
use super::shapes::{Shape, expr_shape, is_builtins, is_site_builtins};
use super::structural::Method;
use super::{Lowering, unsupported};
use crate::Error;
use crate::ir::{Expr, FuncId, MinMaxOp, Rep, Site};

/// The builtins that take a value of a protocol as their first argument.
const PROTOCOL_BUILTINS: [&str; 7] = ["abs", "float", "int", "iter", "len", "reversed", "round"];

impl<'a, 'db> Lowering<'a, 'db> {
    /// `expr`, the call `call`, where a builtin that consumes an iterable,
    /// `len`, or `int`, `float`, `abs` or `round` of a union that is not a
    /// union of numbers, takes a value of a union as its one argument. The
    /// argument runs once, and the call takes the value of each type apart.
    pub(super) fn split_call(&self, expr: &ast::Expr, call: &ast::ExprCall) -> Result<Expr, Error> {
        let name = self.builtin_name(&call.func);
        let name = name.as_deref();
        let consumer = matches!(
            name,
            Some("sum" | "min" | "max" | "any" | "all" | "sorted" | "set" | "frozenset")
                | Some("list" | "tuple" | "enumerate" | "reversed" | "len")
        );
        if let Some(value) = self.protocol_builtin(call, name)? {
            return Ok(value);
        }
        let ([arg], []) = (&*call.arguments.args, &*call.arguments.keywords) else {
            return self.call_expr(call, name);
        };
        // The prelude takes a union of numbers as it is, and the arms take
        // another union.
        let number = matches!(name, Some("int" | "float" | "abs" | "round"));
        let split = match self.rep_of(expr_shape(self.model(), arg)) {
            Some(Rep::Uniform | Rep::ObjectOrNone(_)) if consumer => true,
            Some(Rep::Uniform) if number => !self.is_number_union(arg),
            _ => false,
        };
        if !split {
            return self.call_expr(call, name);
        }
        let value = self.expr(arg)?;
        let Some(reps) = self.union_reps(&value, arg) else {
            return self.substituting_value(arg.range(), value, || self.call_expr(call, name));
        };
        self.by_reps_as(expr, [(value, reps)], &|[value]| {
            self.substituting_value(arg.range(), value, || self.call_expr(call, name))
        })
    }

    /// The call `call` of the builtin `name` on a value of a protocol, as
    /// its first argument, and `None` for another call. The arguments run
    /// once, and each arm of [`Self::protocol_op`] lowers the call again
    /// with the value of its type.
    fn protocol_builtin(
        &self,
        call: &ast::ExprCall,
        name: Option<&str>,
    ) -> Result<Option<Expr>, Error> {
        let Some(name) = PROTOCOL_BUILTINS.into_iter().find(|n| Some(*n) == name) else {
            return Ok(None);
        };
        let ([first, rest @ ..], []) = (&*call.arguments.args, &*call.arguments.keywords) else {
            return Ok(None);
        };
        if rest.len() > 1 {
            return Ok(None);
        }
        let Some(protocol) = self.protocol_of(first) else {
            return Ok(None);
        };
        let value = self.expr(first)?;
        if value.rep() != Rep::Uniform {
            let lower = || self.call_expr(call, Some(name));
            return self
                .substituting_value(first.range(), value, lower)
                .map(Some);
        }
        // `len` and `int` give an `int`, and `float` a `float`, of any type.
        let ret = match name {
            "len" | "int" => Rep::Integer,
            "float" => Rep::Float,
            _ => self.result_rep(call)?,
        };
        let rest: Vec<&ast::Expr> = rest.iter().collect();
        let (args, held) = self.protocol_operands(vec![value], &rest)?;
        let owned = call.clone();
        let first = first.range();
        let value = self.protocol_op(
            call,
            (&protocol, name),
            (args, 0, ret),
            move |this, mut ops| {
                let value = ops.swap_remove(0);
                this.substituting_value(first, value, || {
                    this.substituting(&owned, &held, || this.call_expr(&owned, Some(name)))
                })
            },
        )?;
        Ok(Some(value))
    }

    /// The call `call`, of the builtin `name`, of a member of `math` or
    /// `typing`, or of another callable.
    fn call_expr(&self, call: &ast::ExprCall, name: Option<&str>) -> Result<Expr, Error> {
        match name {
            Some("print") => self.print(call),
            Some("len") => self.len(call),
            Some("abs") => self.abs(call),
            Some("divmod") => self.divmod(call),
            Some("hash") => self.hash(call),
            Some("id") => self.id(call),
            Some("pow") => self.pow(call),
            Some("round") => self.round(call),
            Some("bool") => self.bool(call),
            Some("isinstance") => self.isinstance(call),
            Some("type") => self.type_call(call),
            Some("object") => self.object_call(call),
            Some("issubclass") => self.issubclass(call),
            Some("float") => self.float(call),
            Some("int") => self.int(call),
            Some("str") => self.str(call),
            Some("repr") => self.repr(call),
            Some("format") => self.format_call(call),
            Some("ord") => self.ord(call),
            Some("chr") => self.chr(call),
            Some("list") => self.list_builtin(call),
            Some("tuple") => self.tuple_builtin(call),
            Some("set") => self.set_call(call),
            Some("frozenset") => self.frozenset_call(call),
            Some("dict") => self.dict_call(call),
            Some("min") => self.min_max(call, MinMaxOp::Min),
            Some("max") => self.min_max(call, MinMaxOp::Max),
            Some("sum") => self.sum(call),
            Some("sorted") => self.sorted(call),
            Some("any") => self.any_all(call, "any_of"),
            Some("enumerate") => self.enumerate(call),
            Some("zip") => self.zip(call),
            Some("map") => self.map(call),
            Some("filter") => self.filter(call),
            Some("reversed") => self.reversed(call),
            Some("iter") => self.iter_builtin(call),
            Some("next") => self.next_builtin(call),
            Some("range") => self.range_value(call),
            Some("all") => self.any_all(call, "all_of"),
            Some(name) if let Some(unit) = self.prelude_builtin(name) => {
                self.bound_call(call, (unit, name), None)
            }
            _ => match self.known_name(&call.func) {
                Some((read, Known::Math, member)) => self.math_call(call, read, &member),
                Some((read, Known::Typing, member)) => self.typing_call(call, read, &member),
                Some((read, Known::Dataclasses, member)) => {
                    self.dataclasses_call(call, read, &member)
                }
                Some((read, Known::Re, member)) => {
                    let value = match self.enum_class_of(&call.func) {
                        Some(class) => self.enum_call(call, class)?,
                        None if let Some(class) = self.prelude_exception_call(call) => {
                            self.construct_program_exception(call, class)?
                        }
                        None => {
                            let unit = self.prelude_unit("re").expect("the re of the prelude");
                            self.bound_call(call, (unit, &member), None)?
                        }
                    };
                    self.after_known_read(read, value)
                }
                Some((_, Known::Enum | Known::Sys, _)) | None => match self.sys_stream_call(call) {
                    Some(value) => value,
                    None => self.call(call),
                },
            },
        }
    }

    /// `call` of `print`, a call of the `print` of the prelude. The `file`
    /// of a call is `None` alone, since the module has no other file to
    /// write to.
    pub(super) fn print(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        for keyword in &call.arguments.keywords {
            match keyword.arg.as_ref().map(|name| name.as_str()) {
                None => return Err(unsupported(keyword, "print with **")),
                Some("file") if !keyword.value.is_none_literal_expr() => {
                    return Err(unsupported(keyword, "print to a file"));
                }
                _ => {}
            }
        }
        // The `print` of the prelude itself is for a call that does not
        // go to a copy, and the module has it only for such a call.
        let func = || Ok((self.prelude_named("builtins", "print")?).expect("print in the prelude"));
        let sig = self.prelude_sig("builtins", "print")?;
        if call.arguments.args.iter().any(ast::Expr::is_starred_expr) {
            return self.print_unpacked(call, func()?, &sig);
        }
        // Without a `*xs`, the arguments by place come before the ones by
        // name.
        let value = |i: usize, arg: &ast::Expr| match i < call.arguments.args.len() {
            true => self.printed(arg, call),
            false => self.expr(arg),
        };
        let bound = bound_params_of(call, (sig.def.expect("the def of print"), 0));
        let args = self.each_argument(call, &sig, &bound, &value, false, RestItems::Own)?;
        self.call_with_rest(call, (&func, &sig), args)
    }

    /// `call` of `print` with a `*xs`, through `func`, the `print` of the
    /// prelude, of `sig`, with the tuple of the arguments by place. A lone
    /// `*xs` makes its tuple after the arguments by name, as in CPython.
    fn print_unpacked(
        &self,
        call: &ast::ExprCall,
        func: FuncId,
        sig: &Sig<'a, 'db>,
    ) -> Result<Expr, Error> {
        let site = self.site(call.range());
        for arg in &call.arguments.args {
            let classes = match arg {
                ast::Expr::Starred(starred) => {
                    self.shape_without_function(&starred.value, call.range(), false)?;
                    let item = self.iterated_shape(&starred.value);
                    self.str_classes_in_uniform(item.unwrap_or(Shape::Any))
                }
                arg => {
                    let shape = self.shape_without_function(arg, call.range(), false)?;
                    self.str_classes_in(shape)
                }
            };
            for class in classes {
                self.class_str_or_repr(class, false);
            }
        }
        let def = sig.def.expect("print with a def");
        let mut stmts = Vec::new();
        let (positional, values) =
            self.arguments_by_place(call, &mut stmts, site, &mut |stmts| {
                let mut values: Vec<Option<Expr>> = sig.params.iter().map(|_| None).collect();
                for keyword in &call.arguments.keywords {
                    let name = keyword
                        .arg
                        .as_ref()
                        .expect("a keyword argument with a name");
                    let slot = named_param(def, name)
                        .and_then(|param| Some((values.get_mut(param)?, sig.params.get(param)?)));
                    let Some((slot, rep)) = slot.filter(|(slot, _)| slot.is_none()) else {
                        return Err(unsupported(call, "a call with these arguments"));
                    };
                    let value = self.expr(&keyword.value)?;
                    let value = (self.coerce(value, *rep)).ok_or_else(|| {
                        self.unsupported_type(&keyword.value, "an argument of this type")
                    })?;
                    *slot = Some(read(self.hold(stmts, value)));
                }
                Ok(values)
            })?;
        let tuple = self.prelude_call(call, ("tuple", "list_tuple"), vec![positional])?;
        let rep = *sig.params.first().expect("*values");
        let tuple = (self.coerce(tuple, rep))
            .ok_or_else(|| unsupported(call, "an argument of this type"))?;
        let args = std::iter::once(tuple)
            .chain(
                (values.into_iter().enumerate().skip(1)).map(|(param, value)| {
                    value.unwrap_or_else(|| self.literal_default(sig, param))
                }),
            )
            .collect();
        let value = Expr::Call {
            func,
            args,
            order: None,
            rep: sig.ret,
            site: self.call_site(func, call),
            check: None,
        };
        Ok(Expr::block(stmts, value))
    }

    /// The value of `arg`, an argument by place of `call` of `print`. The
    /// write of an object calls the `str` of its class.
    fn printed(&self, arg: &ast::Expr, call: &ast::ExprCall) -> Result<Expr, Error> {
        let value = self.as_seen(self.expr(arg)?);
        match value.rep() {
            Rep::Object(class) | Rep::ObjectOrNone(class) => {
                self.shape_without_function(arg, call.range(), false)?;
                if self.list_or_none(value.rep()).is_some() {
                    self.list_repr_func(value.rep())?;
                }
                self.class_str_or_repr(class, false);
            }
            Rep::Uniform => {
                let shape = self.uniform_shape(arg, call.range())?;
                for class in self.str_classes_in(shape) {
                    self.class_str_or_repr(class, false);
                }
            }
            // CPython writes the address of the function too, which
            // changes from one run to the next.
            Rep::Func(_) => {
                if !self.is_builtin_func(arg) {
                    return Err(unsupported(arg, "print of a function"));
                }
                return self.repr_at(value, self.site(call.range()));
            }
            _ => {}
        }
        Ok(value)
    }

    /// `len` of one `str` or one object.
    pub(super) fn len(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let ([arg], []) = (&*call.arguments.args, &*call.arguments.keywords) else {
            return Err(unsupported(call, "this call of len"));
        };
        let operand = self.items_expr(arg)?;
        if let Some(class) = self.fixed_tuple(operand.rep()) {
            return Ok(self.tuple_len(operand, class));
        }
        if self.flag_of(arg).is_some() {
            return self.flag_len(call, (operand, arg));
        }
        if operand.rep().class().is_some() {
            return self.special_len(call, operand);
        }
        if operand.rep() == Rep::Uniform
            && let Some(structure) = self.structure(arg)
        {
            if !structure.kind.has_len() {
                return self.len_of_any(call, operand);
            }
            let site = self.site(call.range());
            let call = (operand, Vec::new());
            let len = (self.int_rep(), None);
            return Ok(self.structural_method((arg, structure), Method::Len, call, len, site));
        }
        let site = self.site(call.range());
        let mut stmts = Vec::new();
        let operand = match operand.rep() {
            Rep::Str => operand,
            Rep::StrOrNone => {
                let operand = self.hold(&mut stmts, operand);
                let text = Expr::Str("object of type 'NoneType' has no len()".to_owned());
                self.str_or_type_error(&mut stmts, operand, text, site)
            }
            _ => return Err(self.unsupported_type(arg, "len of this type")),
        };
        let len = Expr::Len {
            operand: Box::new(operand),
            site,
        };
        Ok(Expr::block(stmts, len))
    }

    /// `abs` of one number, where a `bool` counts as an `int`, or of an
    /// object, which calls `__abs__`.
    pub(super) fn abs(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let arg = one_arg(call, "this call of abs")?;
        let operand = self.expr(arg)?;
        match operand.rep() {
            Rep::Float => Ok(Expr::FloatAbs(Box::new(operand))),
            Rep::Int if self.in_prelude() => Ok(Expr::IntAbs {
                operand: Box::new(operand),
                site: self.site(call.range()),
            }),
            Rep::Int | Rep::Integer | Rep::Bool => {
                self.prelude_call(call, ("big", "absolute"), vec![operand])
            }
            Rep::Uniform if self.is_number_union(arg) => {
                self.prelude_call(call, ("number", "absolute"), vec![operand])
            }
            Rep::Object(_) => self.special_unary(call, "__abs__", operand),
            Rep::Str
            | Rep::None
            | Rep::StrOrNone
            | Rep::Uniform
            | Rep::ObjectOrNone(_)
            | Rep::Array(_)
            | Rep::I64
            | Rep::I32
            | Rep::Func(_) => Err(self.unsupported_type(arg, "abs of this type")),
        }
    }

    /// `hash` of a value, as CPython gives it. CPython raises `TypeError`
    /// for a value without a `hash`, and the compiler refuses its type, as
    /// it does for a key of a `dict`.
    pub(super) fn hash(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let arg = one_arg(call, "this call of hash")?;
        if !expr_shape(self.model(), arg).is_some_and(|shape| self.hashable(&shape)) {
            return Err(self.unsupported_type(arg, "hash of this type"));
        }
        let value = self.expr(arg)?;
        let site = self.site(call.range());
        let hash = self.hash_lowered(value, arg, site)?;
        self.prelude_call_exact_at(("big", "int_of_i64"), vec![hash], site)
    }

    /// `type(x)`, the class of `x` as a value.
    fn type_call(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let arg = one_arg(call, "this call of type")?;
        let value = self.expr(arg)?;
        let result = expr_shape(self.model(), call);
        self.type_of(value, arg, result, self.site(call.range()))
    }

    /// `object()`, a new object that is equal to itself alone.
    fn object_call(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        if !call.arguments.is_empty() {
            return Err(unsupported(call, "this call of object"));
        }
        let class = self.prelude_class(PreludeClass::Object);
        Ok(self.new_copy(class, Vec::new(), self.site(call.range())))
    }

    /// `min` or `max` of two or more values. Values of two types, as an
    /// `int` and a `bool`, go to the prelude in the uniform value, so the
    /// result keeps its type.
    pub(super) fn min_max(&self, call: &ast::ExprCall, op: MinMaxOp) -> Result<Expr, Error> {
        if !call.arguments.keywords.is_empty() {
            return self.min_max_named(call, op);
        }
        let [first, rest @ ..] = &*call.arguments.args else {
            return Err(unsupported(call, "min or max of an iterable"));
        };
        if rest.is_empty() {
            return self.min_max_of(call, first, op);
        }
        let first = self.expr(first)?;
        let rep = first.rep();
        let mut rest = (rest.iter().map(|arg| self.expr(arg))).collect::<Result<Vec<_>, _>>()?;
        // The prelude compares the values that are not numbers or `str`s,
        // and values of two types.
        if !matches!(
            rep,
            Rep::Int | Rep::Integer | Rep::Bool | Rep::Float | Rep::Str
        ) || rest.iter().any(|arg| arg.rep() != rep)
        {
            rest.insert(0, first);
            return self.min_max_values(call, op, rest);
        }
        Ok(Expr::MinMax {
            op,
            first: Box::new(first),
            rest,
        })
    }

    /// `pow(a, b)`, which is `a ** b`, and `pow(a, b, m)` of three `int`s,
    /// which the prelude defines.
    pub(super) fn pow(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let (base, exp) = match (&*call.arguments.args, &*call.arguments.keywords) {
            ([base, exp] | [base, exp, ast::Expr::NoneLiteral(_)], []) => (base, exp),
            ([base, exp, modulus], []) => {
                let operands = [
                    (self.expr(base)?, base),
                    (self.expr(exp)?, exp),
                    (self.expr(modulus)?, modulus),
                ];
                return self.split_numbers(call, operands, &|operands| {
                    let int = |arg: &Expr| matches!(arg.rep(), Rep::Int | Rep::Integer | Rep::Bool);
                    if !operands.iter().all(int) {
                        return Err(unsupported(call, "this call of pow"));
                    }
                    let args = operands.map(number_as_integer).into();
                    self.prelude_call(call, ("big", "power_mod"), args)
                });
            }
            _ => return Err(unsupported(call, "this call of pow")),
        };
        let left = self.expr(base)?;
        let right = self.expr(exp)?;
        self.binary_op(call, ast::Operator::Pow, (left, base), (right, exp))
    }

    /// `divmod(a, b)` of two numbers, two `int`s, where a `bool` counts as
    /// an `int`, or two `float`s when one of them is a `float`.
    pub(super) fn divmod(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let ([a, b], []) = (&*call.arguments.args, &*call.arguments.keywords) else {
            return Err(unsupported(call, "this call of divmod"));
        };
        let (left, right) = (self.expr(a)?, self.expr(b)?);
        // A uniform number gives an arm for each of its types.
        self.split_numbers(call, [(left, a), (right, b)], &|[left, right]| {
            self.divmod_lowered(call, (left, a), (right, b))
        })
    }

    /// `divmod(left, right)` of `call` for two numbers of one type each.
    fn divmod_lowered(
        &self,
        call: &ast::ExprCall,
        (left, a): (Expr, &ast::Expr),
        (right, b): (Expr, &ast::Expr),
    ) -> Result<Expr, Error> {
        let int = |rep| matches!(rep, Rep::Int | Rep::Integer | Rep::Bool);
        let number = |rep| int(rep) || rep == Rep::Float;
        match (left.rep(), right.rep()) {
            (l, r) if int(l) && int(r) => {
                let args = vec![number_as_integer(left), number_as_integer(right)];
                self.prelude_call(call, ("big", "divmod_of"), args)
            }
            (l, r) if number(l) && number(r) => {
                let site = self.site(call.range());
                let (stmts, args) = self.float_operands((left, a), (right, b), site)?;
                let value = self.prelude_call(call, ("float", "divmod_of"), args.into())?;
                Ok(Expr::block(stmts, value))
            }
            _ => Err(unsupported(call, "divmod of these types")),
        }
    }

    /// `round(x)` or `round(x, None)` of a number, which gives an `int`,
    /// and `round(x, n)`, which keeps the type of `x`. Only the literal
    /// `None` stands for the missing number of digits.
    pub(super) fn round(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let (arg, digits) = match (&*call.arguments.args, &*call.arguments.keywords) {
            ([arg] | [arg, ast::Expr::NoneLiteral(_)], []) => (arg, None),
            ([arg, digits], []) => (arg, Some(digits)),
            _ => return Err(unsupported(call, "this call of round")),
        };
        let operand = self.expr(arg)?;
        let site = self.site(call.range());
        match (operand.rep(), digits) {
            (Rep::Object(_), digits) => self.special_round(call, operand, digits),
            (Rep::Int | Rep::Integer | Rep::Bool, None) => self.integer_value(operand, arg),
            (Rep::Int | Rep::Integer | Rep::Bool, Some(digits)) => {
                let args = vec![number_as_integer(operand), self.digits(digits)?];
                self.prelude_call(call, ("big", "round_to"), args)
            }
            (Rep::Float, Some(digits)) => {
                let digits = self.digits(digits)?;
                let digits = self.small_value(digits, call, Small::Bound)?;
                Ok(Expr::FloatRoundDigits {
                    operand: Box::new(operand),
                    digits: Box::new(digits),
                    site,
                })
            }
            (Rep::Float, None) => self.prelude_call(call, ("big", "round_float"), vec![operand]),
            (Rep::Uniform, None) if self.is_number_union(arg) => {
                self.prelude_call(call, ("number", "rounded"), vec![operand])
            }
            (Rep::Uniform, Some(digits)) if self.is_number_union(arg) => {
                let digits = self.digits(digits)?;
                self.prelude_call(call, ("number", "rounded_to"), vec![operand, digits])
            }
            (
                Rep::Str
                | Rep::None
                | Rep::StrOrNone
                | Rep::Uniform
                | Rep::ObjectOrNone(_)
                | Rep::Array(_)
                | Rep::I64
                | Rep::I32
                | Rep::Func(_),
                _,
            ) => Err(self.unsupported_type(arg, "round of this type")),
        }
    }

    /// `round(x)` or `round(x, digits)` of `call`, where `object` is the
    /// value of `x`, which calls the `__round__` of the class of the object
    /// without an argument, or with `digits`. CPython passes `digits` to
    /// the method as it is, so it has to be an `int`.
    fn special_round(
        &self,
        call: &ast::ExprCall,
        object: Expr,
        digits: Option<&ast::Expr>,
    ) -> Result<Expr, Error> {
        let class = object.rep().class().expect("an object");
        let method = self
            .method(class, "__round__")
            .ok_or_else(|| unsupported(call, "round of this type"))?;
        let mut args = vec![object];
        if let Some(digits) = digits {
            let value = self.expr(digits)?;
            if !matches!(value.rep(), Rep::Int | Rep::Integer | Rep::Bool)
                && !self.is_int_only(digits)
            {
                return Err(unsupported(digits, "round to this number of digits"));
            }
            args.push(value);
        }
        let model = self.funcs.borrow().get(method.func()).unit.model;
        let params: Vec<usize> = (0..args.len()).collect();
        let value = self.call_special(call, "__round__", args, (&params, &[]))?;
        self.call_result(call, value, Some((model, method.def)))
    }

    /// The number of digits of `round`, an `int`, a `bool`, an object of a
    /// class with `__index__` or a value of a protocol.
    fn digits(&self, digits: &ast::Expr) -> Result<Expr, Error> {
        let lowered = self.expr(digits)?;
        match lowered.rep() {
            Rep::Int | Rep::Integer | Rep::Bool => self.integer_value(lowered, digits),
            Rep::Uniform if self.is_int_only(digits) || self.protocol_of(digits).is_some() => {
                self.integer_value(lowered, digits)
            }
            rep if self.indexes(rep) => self.integer_value(lowered, digits),
            Rep::Float
            | Rep::Str
            | Rep::None
            | Rep::StrOrNone
            | Rep::Uniform
            | Rep::Object(_)
            | Rep::ObjectOrNone(_)
            | Rep::Array(_)
            | Rep::I64
            | Rep::I32
            | Rep::Func(_) => Err(unsupported(digits, "round to this number of digits")),
        }
    }

    /// `bool()`, which is `False`, or `bool(x)`, which is the truth of `x`.
    pub(super) fn bool(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        match (&*call.arguments.args, &*call.arguments.keywords) {
            ([], []) => Ok(Expr::Bool(false)),
            ([arg], []) => self.value_truth(arg, call),
            _ => Err(unsupported(call, "this call of bool")),
        }
    }

    /// `float()`, which is `0.0`, or `float(x)` of a number, of a `str` or of
    /// an object with `__float__` or `__index__`.
    pub(super) fn float(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        match (&*call.arguments.args, &*call.arguments.keywords) {
            ([], []) => Ok(Expr::Float(0.0)),
            ([arg], []) => {
                let lowered = self.expr(arg)?;
                match lowered.rep() {
                    Rep::Int | Rep::Integer | Rep::Bool | Rep::Float => {
                        self.number_as_float(lowered, arg, self.site(call.range()))
                    }
                    Rep::Str => self.prelude_call(call, ("float", "float_of_str"), vec![lowered]),
                    Rep::Uniform if self.is_number_union(arg) => {
                        self.prelude_call(call, ("number", "as_float"), vec![lowered])
                    }
                    Rep::Object(_) => (self.float_by_method(lowered, arg))
                        .ok_or_else(|| self.unsupported_type(arg, "float of this type")),
                    Rep::None
                    | Rep::StrOrNone
                    | Rep::Uniform
                    | Rep::ObjectOrNone(_)
                    | Rep::Array(_)
                    | Rep::I64
                    | Rep::I32
                    | Rep::Func(_) => Err(self.unsupported_type(arg, "float of this type")),
                }
            }
            _ => Err(unsupported(call, "this call of float")),
        }
    }

    /// `str()`, which is `''`, or `str(x)`, as [`Self::str_lowered`] gives it.
    pub(super) fn str(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        match (&*call.arguments.args, &*call.arguments.keywords) {
            ([], []) => Ok(Expr::Str(String::new())),
            ([arg], []) => self.str_lowered(self.expr(arg)?, arg, call.range()),
            _ => Err(unsupported(call, "this call of str")),
        }
    }

    /// `repr(x)` of a value of any rep.
    pub(super) fn repr(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let arg = one_arg(call, "this call of repr")?;
        let lowered = self.expr(arg)?;
        self.repr_lowered(lowered, arg, call.range())
    }

    /// The `repr` of `lowered`, the value of `node`. The conversion covers
    /// `range`.
    pub(super) fn repr_lowered(
        &self,
        lowered: Expr,
        node: &ast::Expr,
        range: TextRange,
    ) -> Result<Expr, Error> {
        match lowered.rep() {
            Rep::Uniform => {
                self.uniform_shape(node, range)?;
            }
            Rep::Object(_) | Rep::ObjectOrNone(_) => {
                self.shape_without_function(node, range, true)?;
            }
            _ => {}
        }
        let site = self.site(range);
        let lowered = self.as_seen(lowered);
        if lowered.rep().func().is_some() && !self.is_builtin_func(node) {
            return Err(unsupported(&range, "the repr of a function"));
        }
        self.repr_at(lowered, site)
    }

    /// The type that the checker gives `node`, and an error for the `str`
    /// at `range` when the type holds a function, which CPython writes with
    /// its address. With `repr`, the conversion is the `repr`.
    pub(super) fn shape_without_function(
        &self,
        node: &ast::Expr,
        range: TextRange,
        repr: bool,
    ) -> Result<Option<Shape>, Error> {
        match expr_shape(self.model(), node) {
            Some(shape) if self.writes_function(&shape, repr) => {
                Err(unsupported(&range, "the repr of a function"))
            }
            shape => Ok(shape),
        }
    }

    /// Returns `true` if the `str` of a value of `shape` needs the `repr`
    /// of a function, `false` otherwise. With `repr`, the conversion is the
    /// `repr`. A container writes the `repr` of each item.
    fn writes_function(&self, shape: &Shape, repr: bool) -> bool {
        match shape {
            shape if self.builtin_func_in(shape).is_some() => false,
            Shape::Function(_) | Shape::BoundMethod(..) | Shape::Callable(..) => true,
            Shape::List(item) | Shape::Set(item) | Shape::TupleOf(item) => {
                self.writes_function(item, true)
            }
            Shape::Dict(key, value) => {
                self.writes_function(key, true) || self.writes_function(value, true)
            }
            Shape::Tuple(items) => items.iter().any(|item| self.writes_function(item, true)),
            Shape::Union(items) => items.iter().any(|item| self.writes_function(item, repr)),
            Shape::Instance(_, items) => {
                items.iter().any(|item| self.writes_function(item, true))
                    || (self.rep_of(Some(shape.clone())).and_then(Rep::class))
                        .is_some_and(|class| self.needs_function_repr(class, repr))
            }
            _ => false,
        }
    }

    /// The type that the checker gives `node`, a uniform value, and an
    /// error for the `repr` at `range` when the type is a function. The
    /// `repr` of a uniform value stops the program when it finds a
    /// function inside.
    pub(super) fn uniform_shape(
        &self,
        node: &ast::Expr,
        range: TextRange,
    ) -> Result<Option<Shape>, Error> {
        match expr_shape(self.model(), node) {
            Some(shape) if self.builtin_func_in(&shape).is_some() => Ok(Some(shape)),
            Some(Shape::Function(_) | Shape::BoundMethod(..) | Shape::Callable(..)) => {
                Err(unsupported(&range, "the repr of a function"))
            }
            shape => Ok(shape),
        }
    }

    /// The `repr` of `value` at `site`.
    pub(super) fn repr_at(&self, value: Expr, site: Site) -> Result<Expr, Error> {
        Ok(match value.rep() {
            Rep::Int | Rep::Float | Rep::Bool => Expr::StrOf {
                operand: Box::new(value),
                site,
            },
            Rep::Str => self.prelude_call_exact_at(("str", "repr_of"), vec![value], site)?,
            rep if self.list_or_none(rep).is_some() => self.list_repr(value, site)?,
            rep @ (Rep::Object(_) | Rep::ObjectOrNone(_)) => {
                let func = self.object_str_or_repr(rep, true).expect("an object");
                generated_call(func, vec![value], Rep::Str, site)
            }
            Rep::None | Rep::StrOrNone => {
                let value = self.coerce(value, Rep::StrOrNone).expect("a str or None");
                self.prelude_call_exact_at(("str", "repr_or_none"), vec![value], site)?
            }
            // The `repr` of a uniform value tests its type when it runs, and
            // finds the function of the builtins that a place holds. CPython
            // writes another function with its address, which changes from
            // one run to the next, so it stops the program.
            Rep::Uniform | Rep::Integer | Rep::Func(_) => {
                self.uniform_repr.set(true);
                Expr::UniformRepr {
                    value: Box::new(self.coerce(value, Rep::Uniform).expect("a uniform value")),
                    site,
                }
            }
            Rep::I64 | Rep::I32 | Rep::Array(_) => {
                unreachable!("the prelude writes no {:?}", value.rep())
            }
        })
    }

    /// `int()`, which is `0`, or `int(x)` of a number, of a `str`, with a base
    /// or without it, or of an object with `__int__` or `__index__`.
    pub(super) fn int(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        match (&*call.arguments.args, &*call.arguments.keywords) {
            ([], []) => Ok(Expr::Int(0)),
            ([arg], []) => {
                let lowered = self.expr(arg)?;
                match lowered.rep() {
                    Rep::Int | Rep::Integer | Rep::Bool => self.integer_value(lowered, arg),
                    Rep::Float if self.in_prelude() => Ok(Expr::FloatAsInt(Box::new(lowered))),
                    Rep::Float => self.prelude_call(call, ("big", "int_of_float"), vec![lowered]),
                    Rep::Str => self.int_of_str(call, lowered, Expr::Int(10)),
                    Rep::Uniform if self.is_number_union(arg) => {
                        self.prelude_call(call, ("number", "truncated"), vec![lowered])
                    }
                    Rep::Object(_) => {
                        let site = self.site(call.range());
                        self.number_of(lowered, &["__int__", "__index__"], self.int_rep(), site)
                            .ok_or_else(|| self.unsupported_type(arg, "int of this type"))
                    }
                    Rep::None
                    | Rep::StrOrNone
                    | Rep::Uniform
                    | Rep::ObjectOrNone(_)
                    | Rep::Array(_)
                    | Rep::I64
                    | Rep::I32
                    | Rep::Func(_) => Err(self.unsupported_type(arg, "int of this type")),
                }
            }
            ([arg, base], []) => self.int_with_base(call, arg, base),
            ([arg], [keyword])
                if keyword
                    .arg
                    .as_ref()
                    .is_some_and(|name| name.as_str() == "base") =>
            {
                self.int_with_base(call, arg, &keyword.value)
            }
            _ => Err(unsupported(call, "this call of int")),
        }
    }

    /// `int(arg, base)` of a `str`, which the prelude defines.
    fn int_with_base(
        &self,
        call: &ast::ExprCall,
        arg: &ast::Expr,
        base: &ast::Expr,
    ) -> Result<Expr, Error> {
        let lowered = self.expr(arg)?;
        if lowered.rep() != Rep::Str {
            return Err(self.unsupported_type(arg, "int with a base of this type"));
        }
        let base = self.small_value(self.expr(base)?, base, Small::Bound)?;
        self.int_of_str(call, lowered, base)
    }

    /// `int(text, base)` of `call`, which fits in 31 bits in the prelude.
    fn int_of_str(&self, call: &ast::ExprCall, text: Expr, base: Expr) -> Result<Expr, Error> {
        let name = match self.in_prelude() {
            true => "small_of_str",
            false => "int_of_str",
        };
        self.prelude_call(call, ("int", name), vec![text, base])
    }

    /// `ord` of a `str`, which the prelude defines.
    pub(super) fn ord(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let arg = one_arg(call, "this call of ord")?;
        let lowered = self.expr(arg)?;
        if lowered.rep() != Rep::Str {
            return Err(self.unsupported_type(arg, "ord of this type"));
        }
        self.prelude_call(call, ("str", "ord_of"), vec![lowered])
    }

    /// `chr` of an `int`, which the prelude defines.
    pub(super) fn chr(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let arg = one_arg(call, "this call of chr")?;
        let code = self.small_value(self.expr(arg)?, arg, Small::Bound)?;
        self.prelude_call(call, ("str", "chr_of"), vec![code])
    }

    /// The name of the function or the class of the builtins that `func`
    /// reads. `None` when `func` reads neither, as a name with the method
    /// `str.lower`. The checker gives `exit` and `quit` the
    /// type `_sitebuiltins.Quitter`, and the prelude defines both as
    /// functions.
    pub(super) fn builtin_name(&self, func: &ast::Expr) -> Option<String> {
        self.builtin_name_of(func.as_name_expr()?)
    }

    /// The name of the function or the class of the builtins that `name`
    /// reads, as [`Self::builtin_name`] gives it.
    pub(super) fn builtin_name_of(&self, name: &ast::ExprName) -> Option<String> {
        let db = self.model().db();
        match expr_shape(self.model(), name)? {
            Shape::Function(def) => {
                (is_builtins(db, def.file) && self.class_around(&def).is_none()).then_some(def.name)
            }
            Shape::Class(class) => is_builtins(db, class.file).then_some(class.name),
            Shape::Instance(class, _)
                if class.name == "Quitter" && is_site_builtins(db, class.file) =>
            {
                Some(name.id.to_string())
            }
            _ => None,
        }
    }
}
