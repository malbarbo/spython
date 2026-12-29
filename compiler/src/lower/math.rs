//! The names of `math`, which an import binds.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;

use super::build::read;
use super::consumer::start_keyword;
use super::imported::KnownRead;
use super::number::{Small, before_integer, number_as_int};
use super::prelude_class::PreludeClass;
use super::shapes::{Shape, expr_shape};
use super::{Lowering, unsupported};
use crate::Error;
use crate::ir::{DivOp, Expr, FloatFunc2, MathFunc, MathFunc2, Rep, Stmt, Tolerance};

impl<'a> Lowering<'a, '_> {
    /// The value of `member`, a constant of `math`, through `imported`.
    pub(super) fn math_constant(
        &self,
        expr: &ast::Expr,
        read: KnownRead,
        member: &str,
    ) -> Result<Expr, Error> {
        let value = match member {
            "pi" => std::f64::consts::PI,
            "e" => std::f64::consts::E,
            "tau" => std::f64::consts::TAU,
            "inf" => f64::INFINITY,
            "nan" => f64::NAN,
            _ => return Err(unsupported(expr, "this name of math")),
        };
        self.after_known_read(read, Expr::Float(value))
    }

    /// A call of `member`, a function of `math`, through `imported`.
    /// `math.floor`, `math.ceil` and `math.trunc` give an `int`,
    /// `math.isnan`, `math.isinf` and `math.isfinite` give a `bool`, and
    /// the others give a `float`.
    pub(super) fn math_call(
        &self,
        call: &ast::ExprCall,
        read: KnownRead,
        member: &str,
    ) -> Result<Expr, Error> {
        let value = match (member, &*call.arguments.args, &*call.arguments.keywords) {
            (_, [x, y], []) if let Some(func) = MathFunc2::of(member) => {
                self.converting_math(call, &[x, y], || {
                    Ok(Expr::Math2Call {
                        func,
                        x: Box::new(self.math_float(x)?),
                        y: Box::new(self.math_float(y)?),
                        site: self.site(call.range()),
                    })
                })?
            }
            ("gcd" | "lcm", args, []) => self.math_fold(call, member, args)?,
            // CPython converts `rel_tol` before `abs_tol` in any order of the
            // call.
            ("isclose", [a, b], keywords) => {
                let mut tolerances = Vec::new();
                for keyword in keywords {
                    let tolerance = match keyword.arg.as_ref().map(|arg| arg.as_str()) {
                        Some("rel_tol") => Tolerance::Rel,
                        Some("abs_tol") => Tolerance::Abs,
                        _ => return Err(unsupported(call, "this call of a function of math")),
                    };
                    tolerances.push((tolerance, &keyword.value));
                }
                tolerances.sort_by_key(|(tolerance, _)| matches!(tolerance, Tolerance::Abs));
                let operands: Vec<_> = [a, b]
                    .into_iter()
                    .chain(keywords.iter().map(|keyword| &keyword.value))
                    .collect();
                self.held_math(call, &operands, |_| {
                    Ok(Expr::IsClose {
                        a: Box::new(self.math_float(a)?),
                        b: Box::new(self.math_float(b)?),
                        tolerances: tolerances
                            .iter()
                            .map(|(tolerance, value)| Ok((*tolerance, self.math_float(value)?)))
                            .collect::<Result<_, Error>>()?,
                        site: self.site(call.range()),
                    })
                })?
            }
            ("fma", [x, y, z], []) => self.converting_math(call, &[x, y, z], || {
                Ok(Expr::Fma {
                    x: Box::new(self.math_float(x)?),
                    y: Box::new(self.math_float(y)?),
                    z: Box::new(self.math_float(z)?),
                    site: self.site(call.range()),
                })
            })?,
            ("hypot", args, []) => {
                let operands: Vec<_> = args.iter().collect();
                self.converting_math(call, &operands, || self.hypot(call, args))?
            }
            (_, [x, y], []) if let Some(func) = FloatFunc2::of(member) => {
                self.converting_math(call, &[x, y], || {
                    Ok(Expr::Float2Call {
                        func,
                        x: Box::new(self.math_float(x)?),
                        y: Box::new(self.math_float(y)?),
                    })
                })?
            }
            ("ldexp", [x, i], []) => self.converting_math(call, &[x, i], || {
                Ok(Expr::Ldexp {
                    x: Box::new(self.math_float(x)?),
                    i: Box::new(self.small_value(self.expr(i)?, i, Small::Bound)?),
                    site: self.site(call.range()),
                })
            })?,
            ("fsum", [arg], []) => self.fsum(call, arg)?,
            ("prod", [arg], keywords) => self.prod(call, arg, keywords)?,
            ("sumprod", [p, q], []) => self.sumprod(call, p, q)?,
            ("dist", [p, q], []) => self.dist(call, p, q)?,
            ("isqrt" | "factorial", [n], []) => {
                let args = vec![self.math_int(n)?];
                self.prelude_call(call, ("math", member), args)?
            }
            // CPython takes `perm(n)` to `factorial(n)`, with its errors.
            ("perm", [n] | [n, ast::Expr::NoneLiteral(_)], []) => {
                let args = vec![self.math_int(n)?];
                self.prelude_call(call, ("math", "factorial"), args)?
            }
            ("comb" | "perm", [n, k], []) => {
                let args = vec![self.math_int(n)?, self.math_int(k)?];
                self.prelude_call(call, ("math", member), args)?
            }
            // CPython takes the logarithm of `x` before it converts `base`.
            ("log", [x, base], []) => self.held_math(call, &[x, base], |stmts| {
                let left = super::read(self.hold(stmts, self.logarithm(call, member, x)?));
                Ok(Expr::Div {
                    op: DivOp::True { ints: false },
                    left: Box::new(left),
                    right: Box::new(self.logarithm(call, member, base)?),
                    site: self.site(call.range()),
                })
            })?,
            ("log" | "log2" | "log10", [x], []) => self.logarithm(call, member, x)?,
            (_, [arg], []) => match self.math_unary(call, member, arg)? {
                Some(value) => value,
                None => return Err(unsupported(call, "this call of a function of math")),
            },
            _ => return Err(unsupported(call, "this call of a function of math")),
        };
        self.after_known_read(read, value)
    }

    /// `math.gcd(*args)` or `math.lcm(*args)` by `member`, whose function in
    /// the prelude takes two `int`s, the result so far and the next one.
    fn math_fold(
        &self,
        call: &ast::ExprCall,
        member: &str,
        args: &[ast::Expr],
    ) -> Result<Expr, Error> {
        // The `gcd` of 0 and a number, and the `lcm` of 1 and a number, is
        // the number without its sign.
        let start = Expr::Int(if member == "gcd" { 0 } else { 1 });
        args.iter().try_fold(start, |result, arg| {
            let args = vec![result, self.math_int(arg)?];
            self.prelude_call(call, ("math", member), args)
        })
    }

    /// What `lower` gives for `call`, a call of a function of `math`, after
    /// `operands`, its arguments in the order of the call, ran.
    fn held_math(
        &self,
        call: &ast::ExprCall,
        operands: &[&ast::Expr],
        lower: impl FnOnce(&mut Vec<Stmt>) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        let mut stmts = Vec::new();
        let held = self.hold_nodes(&mut stmts, operands.iter().copied())?;
        let value = self.substituting(call, &held, || lower(&mut stmts))?;
        Ok(Expr::block(stmts, value))
    }

    /// What `lower` gives for `call`, a call of a function of `math`, whose
    /// arguments `operands` become `float`s. The error of an `int` past the
    /// range of a `float` comes after all of them ran.
    fn converting_math(
        &self,
        call: &ast::ExprCall,
        operands: &[&ast::Expr],
        lower: impl FnOnce() -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        let converts = |operand: &&ast::Expr| {
            !matches!(
                expr_shape(self.model(), *operand),
                Some(Shape::Float | Shape::Bool | Shape::BoolLit(_) | Shape::IntLit(_))
            )
        };
        match operands.split_last() {
            Some((_, before)) if before.iter().any(converts) => {
                self.held_math(call, operands, |_| lower())
            }
            _ => lower(),
        }
    }

    /// The logarithm of `arg` by `member`, a function of `math`. An `int`
    /// past the range of a `float` has one too.
    fn logarithm(
        &self,
        call: &ast::ExprCall,
        member: &str,
        arg: &ast::Expr,
    ) -> Result<Expr, Error> {
        let func = MathFunc::of(member).expect("a logarithm of math");
        let site = self.site(call.range());
        let name = member.to_owned();
        self.of_number(arg, Rep::Float, move |this, number| match number.rep() {
            Rep::Float => Ok(Expr::MathCall {
                func,
                operand: Box::new(number),
                site,
            }),
            _ => {
                let number = vec![this.uniform(before_integer(number))];
                this.prelude_call_exact_at(("math", &name), number, site)
            }
        })
    }

    /// `math.fsum(xs)` of `arg`, an iterable of numbers.
    fn fsum(&self, call: &ast::ExprCall, arg: &ast::Expr) -> Result<Expr, Error> {
        if !self.is_number_shape(self.iterated_shape(arg)) {
            return Err(self.unsupported_type(arg, "fsum of an iterable of this type"));
        }
        let it = self.iter_from(arg, self.items_expr(arg)?, self.site(arg.range()))?;
        self.prelude_call(call, ("math", "fsum"), vec![it])
    }

    /// `math.prod(xs)` or `math.prod(xs, start=start)` of `arg`, an
    /// iterable of numbers. As in CPython, the iterator comes after
    /// `start`.
    fn prod(
        &self,
        call: &ast::ExprCall,
        arg: &ast::Expr,
        keywords: &[ast::Keyword],
    ) -> Result<Expr, Error> {
        if !self.is_number_shape(self.iterated_shape(arg)) {
            return Err(self.unsupported_type(arg, "prod of an iterable of this type"));
        }
        let start =
            start_keyword(keywords).ok_or_else(|| unsupported(call, "this call of prod"))?;
        if let Some(start) =
            start.filter(|start| !self.is_number_shape(expr_shape(self.model(), *start)))
        {
            let what = "prod with a start of this type";
            return Err(self.unsupported_type_of(call, what, start));
        }
        let mut stmts = Vec::new();
        let value = read(self.hold(&mut stmts, self.items_expr(arg)?));
        let start = match start {
            Some(start) => self.expr(start)?,
            None => Expr::Int(1),
        };
        let start = self.uniform(start);
        let start = read(self.hold(&mut stmts, start));
        let it = self.iter_from(arg, value, self.site(arg.range()))?;
        let value = self.prelude_call(call, ("math", "prod"), vec![it, start])?;
        Ok(Expr::block(stmts, value))
    }

    /// The values of `p` and `q`, the arguments of the function `name`,
    /// which run at the end of `stmts`.
    fn two_iterables(
        &self,
        stmts: &mut Vec<Stmt>,
        name: &str,
        [p, q]: [&ast::Expr; 2],
    ) -> Result<[Expr; 2], Error> {
        for arg in [p, q] {
            if !self.is_number_shape(self.iterated_shape(arg)) {
                let what = format!("{name} of an iterable of this type");
                return Err(self.unsupported_type(arg, &what));
            }
        }
        let p = read(self.hold(stmts, self.items_expr(p)?));
        let q = read(self.hold(stmts, self.items_expr(q)?));
        Ok([p, q])
    }

    /// `math.dist(p, q)` of two iterables of numbers. As in CPython, both
    /// arguments run first, and then all of `p` and all of `q`, each with
    /// its length.
    fn dist(&self, call: &ast::ExprCall, p: &ast::Expr, q: &ast::Expr) -> Result<Expr, Error> {
        let mut stmts = Vec::new();
        let [p_value, q_value] = self.two_iterables(&mut stmts, "dist", [p, q])?;
        let ps = self.items_list(call, p, p_value)?;
        let ps = read(self.hold(&mut stmts, ps));
        let qs = self.items_list(call, q, q_value)?;
        let value = self.prelude_call(call, ("math", "dist"), vec![ps, qs])?;
        Ok(Expr::block(stmts, value))
    }

    /// `math.sumprod(p, q)` of two iterables of numbers. As in CPython,
    /// both arguments run first, and then the iterator of `p` and the
    /// iterator of `q`.
    fn sumprod(&self, call: &ast::ExprCall, p: &ast::Expr, q: &ast::Expr) -> Result<Expr, Error> {
        let mut stmts = Vec::new();
        let [p_value, q_value] = self.two_iterables(&mut stmts, "sumprod", [p, q])?;
        let p_it = self.iter_from(p, p_value, self.site(p.range()))?;
        let p_it = read(self.hold(&mut stmts, p_it));
        let q_it = self.iter_from(q, q_value, self.site(q.range()))?;
        let value = self.prelude_call(call, ("math", "sumprod"), vec![p_it, q_it])?;
        Ok(Expr::block(stmts, value))
    }

    /// `math.hypot(*args)` of `call`, which `hypot` of the prelude computes
    /// from a list of the coordinates.
    fn hypot(&self, call: &ast::ExprCall, args: &[ast::Expr]) -> Result<Expr, Error> {
        let list = self.prelude_class(PreludeClass::List);
        let item = self.list_item_rep(Rep::Object(list)).expect("a list");
        let items = args
            .iter()
            .map(|arg| {
                let x = self.math_float(arg)?;
                Ok(self
                    .coerce(x, item)
                    .expect("an item of a list holds a float"))
            })
            .collect::<Result<_, Error>>()?;
        let list = self.new_done(list, [items], self.site(call.range()));
        self.prelude_call(call, ("math", "hypot"), vec![list])
    }

    /// A call of `member`, a function of `math` of one number. `None` when
    /// `member` takes another number of arguments.
    fn math_unary(
        &self,
        call: &ast::ExprCall,
        member: &str,
        arg: &ast::Expr,
    ) -> Result<Option<Expr>, Error> {
        if matches!(
            member,
            "isnan" | "isinf" | "isfinite" | "degrees" | "radians" | "frexp" | "modf"
        ) {
            let args = vec![self.math_float(arg)?];
            return self.prelude_call(call, ("math", member), args).map(Some);
        }
        if let Some(func) = MathFunc::of(member) {
            return Ok(Some(Expr::MathCall {
                func,
                operand: Box::new(self.math_float(arg)?),
                site: self.site(call.range()),
            }));
        }
        if member == "fabs" {
            return Ok(Some(Expr::FloatAbs(Box::new(self.math_float(arg)?))));
        }
        if member == "sqrt" {
            return Ok(Some(Expr::FloatSqrt {
                operand: Box::new(self.math_float(arg)?),
                site: self.site(call.range()),
            }));
        }
        let whole: fn(Box<Expr>) -> Expr = match member {
            "floor" => Expr::FloatFloor,
            "ceil" => Expr::FloatCeil,
            // `int` of a `float` drops its fraction.
            "trunc" => |operand| *operand,
            _ => return Ok(None),
        };
        let site = self.site(call.range());
        let node = arg.range();
        // A number of a union gives the `int` of its type.
        let of_one = move |this: &Self, number: Expr| match number.rep() {
            Rep::Float => {
                let args = vec![whole(Box::new(number))];
                this.prelude_call_exact_at(("big", "int_of_float"), args, site)
            }
            Rep::Integer => Ok(this.uniform(number)),
            _ => Ok(this.uniform(number_as_int(number, &node)?)),
        };
        let reps = self.number_reps(expr_shape(self.model(), arg));
        let value = self.of_number(arg, Rep::Uniform, move |this, number| match &reps {
            Some(reps) if number.rep() == Rep::Uniform => {
                this.by_reps(site, [(number, reps.clone())], &|[number]| {
                    of_one(this, number)
                })
            }
            _ => of_one(this, number),
        })?;
        Ok(Some(value))
    }

    /// What `finish` gives, a value of `ret`, for the number of `arg`, an
    /// `int`, a `bool`, a `float` or a uniform value of them, or the `float`
    /// of an object, which comes from the `__float__` of its class, and
    /// without it from `__index__`, as `PyFloat_AsDouble` takes it. A value
    /// of a protocol takes the way of the type of the value.
    fn of_number(
        &self,
        arg: &ast::Expr,
        ret: Rep,
        finish: impl Fn(&Self, Expr) -> Result<Expr, Error> + 'a,
    ) -> Result<Expr, Error> {
        let operand = self.expr(arg)?;
        if let Some(protocol) = self.protocol_value(&operand, arg) {
            let arg = arg.clone();
            return self.protocol_unary(
                &self.conversion_range(&arg),
                (&protocol, "a function of math"),
                (operand, ret),
                move |this, _, value| finish(this, this.math_number_lowered(value, &arg)?),
            );
        }
        finish(self, self.math_number_lowered(operand, arg)?)
    }

    /// The number of `operand`, the lowered `arg`, as [`Self::of_number`]
    /// takes it for a value of a type other than a protocol.
    fn math_number_lowered(&self, operand: Expr, arg: &ast::Expr) -> Result<Expr, Error> {
        match operand.rep() {
            Rep::Int | Rep::Integer | Rep::Bool | Rep::Float => Ok(operand),
            Rep::Uniform if self.is_number_union(arg) => Ok(operand),
            Rep::Object(_) => (self.float_by_method(operand, arg))
                .ok_or_else(|| self.unsupported_type(arg, "a function of math of this type")),
            Rep::Str
            | Rep::None
            | Rep::StrOrNone
            | Rep::Uniform
            | Rep::ObjectOrNone(_)
            | Rep::Array(_)
            | Rep::I64
            | Rep::I32
            | Rep::Func(_) => Err(self.unsupported_type(arg, "a function of math of this type")),
        }
    }

    /// The `int` of `arg`, an `int`, a `bool` or an object of a class with
    /// `__index__`.
    fn math_int(&self, arg: &ast::Expr) -> Result<Expr, Error> {
        let operand = self.expr(arg)?;
        match operand.rep() {
            Rep::Int | Rep::Integer | Rep::Bool | Rep::Uniform => self.integer_value(operand, arg),
            rep if self.indexes(rep) => self.integer_value(operand, arg),
            Rep::Float
            | Rep::Str
            | Rep::None
            | Rep::StrOrNone
            | Rep::Object(_)
            | Rep::ObjectOrNone(_)
            | Rep::Array(_)
            | Rep::I64
            | Rep::I32
            | Rep::Func(_) => Err(self.unsupported_type(arg, "a function of math of this type")),
        }
    }

    /// The number of `arg` as a `float`. An `int` past the range of a
    /// `float` raises at the call.
    fn math_float(&self, arg: &ast::Expr) -> Result<Expr, Error> {
        let site = self.conversion_site(arg);
        let node = arg.range();
        self.of_number(arg, Rep::Float, move |this, number| match number.rep() {
            Rep::Uniform => this.prelude_call_exact_at(("number", "as_float"), vec![number], site),
            _ => this.number_as_float(number, &node, site),
        })
    }
}
