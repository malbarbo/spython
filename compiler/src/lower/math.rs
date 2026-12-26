//! The names of `math`, which an import binds.

use super::shapes::expr_shape;
use ruff_python_ast as ast;
use ruff_text_size::Ranged;

use super::consumer::start_keyword;
use super::expr::float_value;
use super::imported::LibraryRead;
use super::{Lowering, read, unsupported};
use crate::Error;
use crate::ir::{Choice, DivOp, Expr, FloatFunc2, MathFunc, MathFunc2, Rep, Stmt, Tolerance};

impl<'a> Lowering<'a, '_> {
    /// The value of `member`, a constant of `math`, through `imported`.
    pub(super) fn math_constant(
        &self,
        expr: &ast::Expr,
        read: LibraryRead,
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
        self.after_member(read, Expr::Float(value))
    }

    /// A call of `member`, a function of `math`, through `imported`.
    /// `math.floor`, `math.ceil` and `math.trunc` give an `int`,
    /// `math.isnan`, `math.isinf` and `math.isfinite` give a `bool`, and
    /// the others give a `float`.
    pub(super) fn math_call(
        &self,
        call: &ast::ExprCall,
        read: LibraryRead,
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
            // CPython takes the logarithm of `x` before it converts `base`.
            ("log", [x, base], []) => self.held_math(call, &[x, base], |stmts| {
                let log = |arg| {
                    Ok::<_, Error>(Expr::MathCall {
                        func: MathFunc::of("log").expect("a function of math"),
                        operand: Box::new(self.math_float(arg)?),
                        site: self.site(call.range()),
                    })
                };
                let left = super::read(self.hold(stmts, log(x)?));
                Ok(Expr::Div {
                    op: DivOp::True { ints: false },
                    left: Box::new(left),
                    right: Box::new(log(base)?),
                    site: self.site(call.range()),
                })
            })?,
            (_, [arg], []) => match self.math_unary(call, member, arg)? {
                Some(value) => value,
                None => return Err(unsupported(call, "this call of a function of math")),
            },
            _ => return Err(unsupported(call, "this call of a function of math")),
        };
        self.after_member(read, value)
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
        let mut held = Vec::new();
        for operand in operands {
            let value = self.expr(operand)?;
            held.push((operand.range(), self.hold_value(&mut stmts, value)));
        }
        let mut converted = Vec::new();
        let value = self.substituting(call, &held, || lower(&mut converted))?;
        stmts.extend(converted);
        Ok(Expr::block(stmts, value))
    }

    /// `math.fsum(xs)` of `arg`, an iterable of numbers.
    fn fsum(&self, call: &ast::ExprCall, arg: &ast::Expr) -> Result<Expr, Error> {
        if !self.is_number_shape(self.item_of(arg)) {
            return Err(unsupported(arg, "fsum of an iterable of this type"));
        }
        let it = self.iter_from(arg, self.expr(arg)?, self.site(arg.range()))?;
        self.module_call(call, "math", "fsum", vec![it])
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
        if !self.is_number_shape(self.item_of(arg)) {
            return Err(unsupported(arg, "prod of an iterable of this type"));
        }
        let start =
            start_keyword(keywords).ok_or_else(|| unsupported(call, "this call of prod"))?;
        if start.is_some_and(|start| !self.is_number_shape(expr_shape(self.model(), start))) {
            return Err(unsupported(call, "prod with a start of this type"));
        }
        let mut stmts = Vec::new();
        let value = read(self.hold(&mut stmts, self.expr(arg)?));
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

    /// The values of `p` and `q`, the arguments of the function `name`,
    /// which run at the end of `stmts`.
    fn two_iterables(
        &self,
        stmts: &mut Vec<Stmt>,
        name: &str,
        [p, q]: [&ast::Expr; 2],
    ) -> Result<[Expr; 2], Error> {
        for arg in [p, q] {
            if !self.is_number_shape(self.item_of(arg)) {
                let what = format!("{name} of an iterable of this type");
                return Err(unsupported(arg, &what));
            }
        }
        let p = read(self.hold(stmts, self.expr(p)?));
        let q = read(self.hold(stmts, self.expr(q)?));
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
        let value = self.module_call(call, "math", "dist", vec![ps, qs])?;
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
        let value = self.module_call(call, "math", "sumprod", vec![p_it, q_it])?;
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
        let reps = match self.union_reps(&operand, arg) {
            Some(reps) => reps,
            None => vec![operand.rep()],
        };
        let value = self.by_reps(self.site(call.range()), [(operand, reps)], &|[operand]| {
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
        if let Some(protocol) = self.protocol_value(&operand, arg) {
            let value = (operand, Rep::Float);
            return self.protocol_unary(arg, &protocol, value, |this, arg, value| {
                float_value(this.math_number_of(value, arg)?, arg)
            });
        }
        self.math_number_of(operand, arg)
    }

    /// The number of `operand`, the lowered `arg`, as [`Self::math_number`]
    /// gives it for a value of a type other than a protocol.
    fn math_number_of(&self, operand: Expr, arg: &ast::Expr) -> Result<Expr, Error> {
        match operand.rep() {
            Rep::Int | Rep::Bool | Rep::Float => Ok(operand),
            Rep::Uniform if self.is_number_union(arg) => Ok(operand),
            Rep::Object(_) => (self.float_of(operand, arg))
                .ok_or_else(|| unsupported(arg, "a function of math of this type")),
            Rep::Str
            | Rep::None
            | Rep::StrOrNone
            | Rep::Uniform
            | Rep::ObjectOrNone(_)
            | Rep::Array(_)
            | Rep::I64
            | Rep::I32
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
            | Rep::I64
            | Rep::I32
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
