//! The names of `math`, which an import binds.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;
use ty_python_semantic::types::lowering::expr_shape;

use super::consumer::start_keyword;
use super::expr::float_value;
use super::generator::Consume;
use super::index::FLOAT_METHODS;
use super::{Lowering, read, unsupported};
use crate::Error;
use crate::ir::{Choice, Expr, FloatFunc2, MathFunc, MathFunc2, Rep, Tolerance};

impl<'a> Lowering<'a, '_> {
    /// The value of `member`, a constant of `math`, through `imported`.
    pub(super) fn math_constant(
        &self,
        expr: &ast::Expr,
        imported: &ast::ExprName,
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
        self.after_import(imported, Expr::Float(value))
    }

    /// A call of `member`, a function of `math`, through `imported`.
    /// `math.floor`, `math.ceil` and `math.trunc` give an `int`,
    /// `math.isnan`, `math.isinf` and `math.isfinite` give a `bool`, and
    /// the others give a `float`.
    pub(super) fn math_call(
        &self,
        call: &ast::ExprCall,
        imported: &ast::ExprName,
        member: &str,
    ) -> Result<Expr, Error> {
        let known = matches!(
            member,
            "floor"
                | "ceil"
                | "trunc"
                | "sqrt"
                | "isnan"
                | "isinf"
                | "isfinite"
                | "fabs"
                | "fmod"
                | "gcd"
                | "factorial"
                | "log"
                | "degrees"
                | "radians"
                | "ldexp"
                | "hypot"
                | "fma"
                | "isclose"
                | "isqrt"
                | "lcm"
                | "comb"
                | "perm"
                | "frexp"
                | "modf"
                | "fsum"
                | "prod"
                | "sumprod"
                | "dist"
        ) || MathFunc::of(member).is_some()
            || MathFunc2::of(member).is_some()
            || FloatFunc2::of(member).is_some();
        if !known {
            return Err(unsupported(call, "this function of math"));
        }
        let value = match (member, &*call.arguments.args, &*call.arguments.keywords) {
            (_, [x, y], []) if let Some(func) = MathFunc2::of(member) => Expr::Math2Call {
                func,
                x: Box::new(self.math_float(x)?),
                y: Box::new(self.math_float(y)?),
                site: self.site(call.range()),
            },
            ("gcd", args, []) => Expr::IntGcd {
                args: args
                    .iter()
                    .map(|arg| self.math_int(arg))
                    .collect::<Result<_, _>>()?,
                site: self.site(call.range()),
            },
            ("lcm", args, []) => Expr::IntLcm {
                args: args
                    .iter()
                    .map(|arg| self.math_int(arg))
                    .collect::<Result<_, _>>()?,
                site: self.site(call.range()),
            },
            ("isclose", [a, b], keywords) => Expr::IsClose {
                a: Box::new(self.math_float(a)?),
                b: Box::new(self.math_float(b)?),
                tolerances: keywords
                    .iter()
                    .map(|keyword| {
                        let tolerance = match keyword.arg.as_ref().map(|arg| arg.as_str()) {
                            Some("rel_tol") => Tolerance::Rel,
                            Some("abs_tol") => Tolerance::Abs,
                            _ => return Err(unsupported(call, "this call of a function of math")),
                        };
                        Ok((tolerance, self.math_float(&keyword.value)?))
                    })
                    .collect::<Result<_, _>>()?,
                site: self.site(call.range()),
            },
            ("fma", [x, y, z], []) => Expr::Fma {
                x: Box::new(self.math_float(x)?),
                y: Box::new(self.math_float(y)?),
                z: Box::new(self.math_float(z)?),
                site: Some(self.site(call.range())),
            },
            ("hypot", args, []) => self.hypot(call, args)?,
            (_, [x, y], []) if let Some(func) = FloatFunc2::of(member) => Expr::Float2Call {
                func,
                x: Box::new(self.math_float(x)?),
                y: Box::new(self.math_float(y)?),
            },
            ("ldexp", [x, i], []) => Expr::Ldexp {
                x: Box::new(self.math_float(x)?),
                i: Box::new(self.math_int(i)?),
                site: self.site(call.range()),
            },
            ("fsum", [arg], []) => self.fsum(call, arg)?,
            ("prod", [arg], keywords) => self.prod(call, arg, keywords)?,
            ("sumprod", [p, q], []) => self.sumprod(call, p, q)?,
            ("dist", [p, q], []) => self.dist(call, p, q)?,
            ("isqrt", [n], []) => {
                let args = vec![self.math_int(n)?];
                self.prelude_call(call, "math", member, args)?
            }
            ("comb" | "perm", [n, k], []) => Expr::IntChoose {
                choice: if member == "comb" {
                    Choice::Comb
                } else {
                    Choice::Perm
                },
                n: Box::new(self.math_int(n)?),
                k: Box::new(self.math_int(k)?),
                site: self.site(call.range()),
            },
            // CPython takes `perm(n)` to `factorial(n)`, with its errors.
            ("factorial" | "perm", [n], []) => {
                let args = vec![self.math_int(n)?];
                self.prelude_call(call, "math", "factorial", args)?
            }
            ("fmod", [x, y], []) => Expr::Fmod {
                x: Box::new(self.math_float(x)?),
                y: Box::new(self.math_float(y)?),
                site: self.site(call.range()),
            },
            ("log", [x, base], []) => Expr::LogBase {
                operand: Box::new(self.math_float(x)?),
                base: Box::new(self.math_float(base)?),
                site: self.site(call.range()),
            },
            (_, [arg], []) => match self.math_unary(call, member, arg)? {
                Some(value) => value,
                None => return Err(unsupported(call, "this call of a function of math")),
            },
            _ => return Err(unsupported(call, "this call of a function of math")),
        };
        self.after_import(imported, value)
    }

    /// `math.fsum(xs)` of `arg`, an iterable of numbers. A generator gives
    /// its first iterable first, and its values one at a time, up to the
    /// first sum that overflows.
    fn fsum(&self, call: &ast::ExprCall, arg: &ast::Expr) -> Result<Expr, Error> {
        if !self.is_number_shape(self.item_of(arg)) {
            return Err(unsupported(arg, "fsum of an iterable of this type"));
        }
        if let ast::Expr::Generator(generator) = arg {
            let (stmts, state) = self.generator_call(call, generator, Consume::Fsum)?;
            let value = self.module_call(call, "math", "fsum_total", vec![state])?;
            return Ok(Expr::block(stmts, value));
        }
        let (stmts, value) = self.held_iterable(call, arg)?;
        let it = self.iter_from(arg, value, self.site(arg.range()))?;
        let value = self.module_call(call, "math", "fsum", vec![it])?;
        Ok(Expr::block(stmts, value))
    }

    /// `math.prod(xs)` or `math.prod(xs, start=start)` of `arg`, an
    /// iterable of numbers. As in CPython, the iterator comes after
    /// `start`, and a generator gives its first iterable before `start`,
    /// and its values after.
    fn prod(
        &self,
        call: &ast::ExprCall,
        arg: &ast::Expr,
        keywords: &[ast::Keyword],
    ) -> Result<Expr, Error> {
        if !self.is_number_shape(self.item_of(arg)) {
            return Err(unsupported(arg, "prod of an iterable of this type"));
        }
        let start =
            start_keyword(keywords).ok_or_else(|| unsupported(call, "this call of prod"))?;
        if start.is_some_and(|start| !self.is_number_shape(expr_shape(self.model(), start))) {
            return Err(unsupported(call, "prod with a start of this type"));
        }
        let (mut stmts, value) = self.held_iterable(call, arg)?;
        let start = match start {
            Some(start) => self.expr(start)?,
            None => Expr::Int(1),
        };
        let start = self
            .coerce(start, Rep::Uniform)
            .expect("a number in a union");
        let start = read(self.hold(&mut stmts, start));
        let it = self.iter_from(arg, value, self.site(arg.range()))?;
        let value = self.module_call(call, "math", "prod", vec![it, start])?;
        Ok(Expr::block(stmts, value))
    }

    /// `math.sumprod(p, q)` of two iterables of numbers, and not of a
    /// generator. Both arguments
    /// run before the iterator of `p`, and that one before the iterator of
    /// `q`, as in CPython.
    fn sumprod(&self, call: &ast::ExprCall, p: &ast::Expr, q: &ast::Expr) -> Result<Expr, Error> {
        for arg in [p, q] {
            // CPython takes the items of `p` and `q` in turns, and a
            // generator would give all of its items first.
            if arg.is_generator_expr() {
                return Err(unsupported(arg, "sumprod of a generator"));
            }
            if !self.is_number_shape(self.item_of(arg)) {
                return Err(unsupported(arg, "sumprod of an iterable of this type"));
            }
        }
        self.two_iters(call, "sumprod", p, q)
    }

    /// `math.dist(p, q)` of two iterables of numbers. CPython makes a tuple
    /// of `p` and then of `q`, after both arguments, so a generator gives
    /// its first iterable with its argument, and its values after.
    fn dist(&self, call: &ast::ExprCall, p: &ast::Expr, q: &ast::Expr) -> Result<Expr, Error> {
        for arg in [p, q] {
            if !self.is_number_shape(self.item_of(arg)) {
                return Err(unsupported(arg, "dist of an iterable of this type"));
            }
        }
        self.two_iters(call, "dist", p, q)
    }

    /// The call `call` of `name` of the module `math` of the prelude with
    /// an iterator over `p` and one over `q`. Both arguments run first, as
    /// [`Self::held_iterable`] gives them, and then the iterator of `p` and
    /// the iterator of `q`.
    fn two_iters(
        &self,
        call: &ast::ExprCall,
        name: &str,
        p: &ast::Expr,
        q: &ast::Expr,
    ) -> Result<Expr, Error> {
        let (mut stmts, p_value) = self.held_iterable(call, p)?;
        let (q_stmts, q_value) = self.held_iterable(call, q)?;
        stmts.extend(q_stmts);
        let p_it = self.iter_from(p, p_value, self.site(p.range()))?;
        let p_it = read(self.hold(&mut stmts, p_it));
        let q_it = self.iter_from(q, q_value, self.site(q.range()))?;
        let value = self.module_call(call, "math", name, vec![p_it, q_it])?;
        Ok(Expr::block(stmts, value))
    }

    /// `math.hypot(*args)` of `call`, which `hypot` of the prelude computes
    /// from a list of the coordinates.
    fn hypot(&self, call: &ast::ExprCall, args: &[ast::Expr]) -> Result<Expr, Error> {
        let list = self
            .list_copy()
            .ok_or_else(|| unsupported(call, "this call of a function of math"))?;
        let item = self.list_item_of(Rep::Object(list)).expect("a list");
        let items = args
            .iter()
            .map(|arg| {
                let x = self.math_float(arg)?;
                Ok(self
                    .coerce(x, item)
                    .expect("an item of a list holds a float"))
            })
            .collect::<Result<_, Error>>()?;
        let list = self.list_from(list, items, self.site(call.range()));
        self.module_call(call, "math", "hypot", vec![list])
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
            return self.prelude_call(call, "math", member, args).map(Some);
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
        let operand = self.math_number(arg)?;
        // A uniform number gives the `int` of its class, and a `float`
        // drops the fraction.
        let reps = match self.union_reps(&operand, arg)? {
            Some(reps) => reps,
            None => vec![operand.rep()],
        };
        let value = self.by_reps([(operand, reps)], &|[operand]| {
            if operand.rep() != Rep::Float {
                return self.int_value(operand, arg);
            }
            Ok(Expr::FloatAsInt {
                operand: Box::new(whole(Box::new(operand))),
                site: self.site(call.range()),
            })
        })?;
        Ok(Some(value))
    }

    /// The number of `arg`, an `int`, a `bool`, a `float` or a uniform
    /// value of them, or the `float` of an object, which comes from the
    /// `__float__` of its class, and without it from `__index__`, as
    /// `PyFloat_AsDouble` takes it. A value of a protocol gives the `float`
    /// of the type of the value.
    fn math_number(&self, arg: &ast::Expr) -> Result<Expr, Error> {
        let operand = self.expr(arg)?;
        match operand.rep() {
            Rep::Int | Rep::Bool | Rep::Float => Ok(operand),
            Rep::Uniform if self.is_number_union(arg) => Ok(operand),
            Rep::Uniform if let Some(protocol) = self.protocol_value(&operand, arg) => {
                let site = self.conversion_site(arg);
                let range = arg.range();
                let operands = (vec![operand], 0, Rep::Float);
                self.protocol_op(arg, &protocol, operands, move |this, mut operands| {
                    let value = operands.swap_remove(0);
                    if value.rep().class().is_none() {
                        return float_value(value, &range);
                    }
                    (this.number_of(value, &FLOAT_METHODS, Rep::Float, site))
                        .ok_or_else(|| unsupported(&range, "a function of math of this type"))
                })
            }
            Rep::Object(_) => (self.float_of(operand, arg))
                .ok_or_else(|| unsupported(arg, "a function of math of this type")),
            Rep::Str
            | Rep::None
            | Rep::StrOrNone
            | Rep::Uniform
            | Rep::ObjectOrNone(_)
            | Rep::Array(_)
            | Rep::Hash
            | Rep::Func(_) => Err(unsupported(arg, "a function of math of this type")),
        }
    }

    /// The `int` of `arg`, an `int`, a `bool` or an object of a class with
    /// `__index__`.
    fn math_int(&self, arg: &ast::Expr) -> Result<Expr, Error> {
        let operand = self.expr(arg)?;
        match operand.rep() {
            Rep::Int | Rep::Bool | Rep::Uniform => self.int_value(operand, arg),
            rep if self.indexes(rep) => self.int_value(operand, arg),
            Rep::Float
            | Rep::Str
            | Rep::None
            | Rep::StrOrNone
            | Rep::Object(_)
            | Rep::ObjectOrNone(_)
            | Rep::Array(_)
            | Rep::Hash
            | Rep::Func(_) => Err(unsupported(arg, "a function of math of this type")),
        }
    }

    /// The number of `arg` as a `float`.
    fn math_float(&self, arg: &ast::Expr) -> Result<Expr, Error> {
        let operand = self.math_number(arg)?;
        if operand.rep() == Rep::Uniform {
            return self.prelude_call(arg, "number", "as_float", vec![operand]);
        }
        float_value(operand, arg)
    }
}
