//! The intrinsics: the functions that the prelude calls and that the compiler
//! writes in place, and the machine integers that they work on.

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};

use super::build::{generated_call, if_exact, param, quiet_call, switch};
use super::call::one_arg;
use super::class_test::Leaf;
use super::enums::StrTest;
use super::reps::arg_rep;
use super::shapes::{Shape, expr_shape};
use super::special::{class_pairs_body, same_pairs};
use super::{Lowering, Op, Side, unsupported};
use crate::ir::{
    ArrayId, Case, ClassId, CmpOp, CodePointSet, Expr, MachineOp, MachineUnaryOp, MathFunc, Rep,
    Site, Stmt, Wasi,
};
use crate::{Error, NOT_SUPPORTED};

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
            ("same_class", None) => Self::SameClass,
            _ => unreachable!("the intrinsic {name} of two operands"),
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

impl Lowering<'_, '_> {
    /// `other`, a value of any rep, as an object of `class` when its class
    /// is exactly `class`, and `None` otherwise, as an object or `None`.
    fn exact_of(&self, class: ClassId, other: Expr) -> Expr {
        let rep = Rep::ObjectOrNone(class);
        let other = self.uniform(other);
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
        quiet_call(func, vec![other], rep)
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
        if found.is_empty() && !any {
            return Ok(Expr::after(value, self.uniform(Expr::None)));
        }
        let site = self.site(call.range());
        let body = move |this: &Self, classes: Vec<(ClassId, &'static str)>| {
            let arm = |name: &'static str, exact: Expr| {
                let class = exact.rep().class().expect("an object");
                let func = this.method(class, name).expect("a method").func();
                let ret = this.funcs.borrow().get(func).ret;
                let receiver = super::build::widen(exact, this.self_rep(func));
                let number = generated_call(func, vec![receiver], ret, Site::Caller);
                vec![Stmt::Return(Some(this.uniform(number)))]
            };
            Ok(vec![
                switch(|| param(0, rep), classes, arm),
                Stmt::Return(Some(this.uniform(Expr::None))),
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

    /// Returns `true` if `shape` is the class `Op` of the intrinsics, whose
    /// value is an operator, `false` otherwise.
    pub(super) fn is_op(&self, shape: &Shape) -> bool {
        matches!(shape, Shape::Instance(class, _)
            if Some(class.file) == self.intrinsics && class.name == "Op")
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
                    site: Site::Never,
                })
            }
            "nearest" => arg().map(Expr::FloatRound),
            "sqrt" => arg().map(|operand| Expr::FloatSqrt {
                operand,
                site: self.site(call.range()),
            }),
            _ if let Some(func) = name.strip_prefix("float_").and_then(MathFunc::of) => {
                arg().map(|operand| Expr::MathCall {
                    func,
                    operand,
                    site: self.site(call.range()),
                })
            }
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
                return self.type_name(*value, node, Site::Never);
            }
            "traceback_name" => {
                let node = (call.arguments.args.first()).expect("an exception");
                let value = arg().expect("an exception");
                return self.class_test(Leaf::Traceback, *value, node, Site::Never);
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
                return self.hash_lowered(*arg, call, Site::Caller);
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
                        self.uniform(*like),
                        self.coerce(*name, Rep::StrOrNone).expect("a str or None"),
                        self.narrow(*value, Rep::Integer, Site::Never),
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
                let value = self.uniform(*value);
                Expr::ClassIdOf(Box::new(value))
            }),
            "identity" => arg().map(|value| {
                let object = match value.rep() {
                    Rep::Object(_) => *value,
                    _ => self.uniform(*value),
                };
                self.identity(object, Site::Caller)
            }),
            "is_int_member" => arg().map(|value| {
                let value = self.uniform(*value);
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
                    Site::Caller,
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
            _ if let Some(op) = machine_function(name) => {
                let (left, right) = arg().zip(arg()).expect("the two operands");
                return machine(call, op, *left, *right);
            }
            _ if let Some(op) = machine_unary_function(name) => {
                let operand = arg().expect("the operand");
                assert_eq!(operand.rep(), op.reps().0, "the operand of {op:?}");
                Some(Expr::MachineUnary { op, operand })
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
            "stop_unsupported" => {
                let [ast::Expr::StringLiteral(what)] = &*call.arguments.args else {
                    unreachable!("stop_unsupported takes the text of a name");
                };
                let text = format!("{NOT_SUPPORTED}{}", what.value.to_str());
                Some(Expr::Stop {
                    text: Box::new(Expr::Str(text)),
                    site: self.site(call.range()),
                })
            }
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
            "captured_output" => Some(Expr::ExampleOutput),
            "captured_exception" => Some(Expr::ExampleException),
            _ => None,
        };
        lowered.ok_or_else(|| unsupported(call, "this call of an intrinsic"))
    }

    /// The type of the array of `call`, a call of an intrinsic that gives a
    /// new array, which the annotation of its target gives.
    fn annotated_array(&self, call: &ast::ExprCall) -> Result<ArrayId, Error> {
        let annotated = self.context.annotation.get();
        let file = self.context.unit.get().file;
        match annotated.filter(|(at, range, _)| *at == file && *range == call.range()) {
            Some((_, _, Rep::Array(array))) => Ok(array),
            _ => Err(unsupported(call, "an array without an annotation")),
        }
    }
}

/// The instruction of `name`, a function of the intrinsics on two machine
/// integers.
fn machine_function(name: &str) -> Option<MachineOp> {
    Some(match name {
        "i32_lt_u" | "i64_lt_u" => MachineOp::LtU,
        "i64_div_s" => MachineOp::DivS,
        "i64_div_u" => MachineOp::DivU,
        "i64_rem_s" => MachineOp::RemS,
        "i64_rem_u" => MachineOp::RemU,
        "i64_rotl" => MachineOp::Rotl,
        "i64_shr_u" => MachineOp::ShrU,
        _ => return None,
    })
}

/// The instruction of `name`, a function of the intrinsics on one operand
/// that takes or gives a machine integer.
fn machine_unary_function(name: &str) -> Option<MachineUnaryOp> {
    Some(match name {
        "float_i64" => MachineUnaryOp::TruncS,
        "i64_clz" => MachineUnaryOp::Clz,
        "i64_float" => MachineUnaryOp::ToFloatS,
        "i64_i32" => MachineUnaryOp::Wrap,
        "u32_i64" => MachineUnaryOp::ExtendU,
        "u64_float" => MachineUnaryOp::ToFloatU,
        _ => return None,
    })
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

/// `op` of `node` on two machine integers of the same type.
pub(super) fn machine_binary(
    node: &impl Ranged,
    op: ast::Operator,
    left: Expr,
    right: Expr,
) -> Result<Expr, Error> {
    let op = match op {
        ast::Operator::Add => MachineOp::Add,
        ast::Operator::Sub => MachineOp::Sub,
        ast::Operator::Mult => MachineOp::Mul,
        ast::Operator::BitAnd => MachineOp::And,
        ast::Operator::BitOr => MachineOp::Or,
        ast::Operator::BitXor => MachineOp::Xor,
        ast::Operator::LShift => MachineOp::Shl,
        ast::Operator::RShift => MachineOp::ShrS,
        _ => return Err(unsupported(node, "this operator on a machine integer")),
    };
    machine(node, op, left, right)
}

/// The comparison `c` of two machine integers of the same type, with its
/// one operator in `ops`. The checker lets `==` take any value, which would
/// make `h == -1` always false.
pub(super) fn machine_compare(
    c: &ast::ExprCompare,
    ops: &[CmpOp],
    operands: Vec<(Expr, &ast::Expr)>,
) -> Result<Expr, Error> {
    let (Ok([(left, _), (right, _)]), [op]) = (<[_; 2]>::try_from(operands), ops) else {
        return Err(unsupported(c, "a chain of comparisons of machine integers"));
    };
    let op = match op {
        CmpOp::Eq => MachineOp::Eq,
        CmpOp::Ne => MachineOp::Ne,
        CmpOp::Lt => MachineOp::LtS,
        _ => return Err(unsupported(c, "this comparison of machine integers")),
    };
    machine(c, op, left, right)
}

/// The instruction `op` of `node` on `left` and `right`, two machine
/// integers of the same type. A constant count of a shift or a rotation
/// has to be below the width of the type, because WASM takes only the low
/// bits of the count and Python would shift by all of them.
fn machine(node: &impl Ranged, op: MachineOp, left: Expr, right: Expr) -> Result<Expr, Error> {
    if left.rep() != right.rep() {
        return Err(unsupported(
            node,
            "a machine integer with a value of another type",
        ));
    }
    let shift = matches!(
        op,
        MachineOp::Shl | MachineOp::ShrS | MachineOp::ShrU | MachineOp::Rotl
    );
    if shift && !count_in_width(&right) {
        return Err(unsupported(node, "a shift outside the width of the type"));
    }
    Ok(Expr::Machine {
        op,
        left: Box::new(left),
        right: Box::new(right),
    })
}

/// Returns `true` if `count`, the count of a shift, is below the width of
/// its type or is not a constant, `false` otherwise.
fn count_in_width(count: &Expr) -> bool {
    match *count {
        Expr::MachineConst { value, rep } => rep
            .machine_bits()
            .is_some_and(|bits| (0..i64::from(bits)).contains(&value)),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn a_machine_integer_compares_with_its_own_type_alone() {
        let parsed = ruff_python_parser::parse_expression("h == -1").expect("an expression");
        let ast::Expr::Compare(c) = parsed.expr() else {
            panic!("a comparison");
        };
        let [right_node] = c.comparators() else {
            panic!("one comparator");
        };
        let compare = |right| {
            let operands = vec![(param(0, Rep::I64), c.first_operand()), (right, right_node)];
            machine_compare(c, &[CmpOp::Eq], operands)
        };
        assert!(compare(Expr::Int(-1)).is_err());
        assert!(compare(param(1, Rep::I64)).is_ok());
        let node = TextRange::default();
        let and = |right| machine_binary(&node, ast::Operator::BitAnd, param(0, Rep::I64), right);
        assert!(and(Expr::Int(1)).is_err());
        assert!(and(param(1, Rep::I64)).is_ok());
    }

    #[test]
    fn a_constant_count_of_a_shift_is_below_the_width() {
        let node = TextRange::default();
        for op in [
            MachineOp::Shl,
            MachineOp::ShrS,
            MachineOp::ShrU,
            MachineOp::Rotl,
        ] {
            let shift = |count| machine(&node, op, param(0, Rep::I64), count);
            let constant = |value| Expr::MachineConst {
                value,
                rep: Rep::I64,
            };
            assert!(shift(constant(0)).is_ok());
            assert!(shift(constant(63)).is_ok());
            assert!(shift(constant(64)).is_err());
            assert!(shift(constant(-1)).is_err());
            assert!(
                shift(Expr::MachineOfInt {
                    value: Box::new(Expr::Int(64)),
                    rep: Rep::I64,
                })
                .is_ok()
            );
        }
    }
}
