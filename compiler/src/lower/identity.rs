//! The identity of an object, which `id` gives and `is` compares.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;
use ty_python_semantic::types::KnownClass;

use super::build::{generated_call, param, quiet_call, switch};
use super::call::one_arg;
use super::class_test::primitive_tests;
use super::prelude_class::PreludeClass;
use super::shapes::{Shape, expr_shape};
use super::{Error, Lowering, unsupported};
use crate::ir::{ArithOp, ClassId, Expr, FuncId, LogicOp, Rep, Site, Stmt};

/// The address of an object in CPython on Linux is a multiple of 16, and
/// the `id` of an object is 16 times its identity.
const ALIGN: i32 = 16;

impl Lowering<'_, '_> {
    /// `id(x)`, 16 times the identity of the object `x`.
    pub(super) fn id(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let arg = one_arg(call, "this call of id")?;
        if !expr_shape(self.model(), arg).is_some_and(|shape| self.has_identity(&shape)) {
            return Err(self.unsupported_type(arg, "id of this type"));
        }
        let object = self.expr(arg)?;
        if !matches!(object.rep(), Rep::Object(_) | Rep::Uniform) {
            return Err(self.unsupported_type(arg, "id of this type"));
        }
        let site = self.site(call.range());
        Ok(Expr::Arith {
            op: ArithOp::Mul,
            left: Box::new(self.identity(object, site)),
            right: Box::new(Expr::Int(ALIGN)),
            site,
        })
    }

    /// The identity of `object`, an object or a uniform value that holds
    /// one, which stops the program at `site` when it runs out of numbers.
    pub(super) fn identity(&self, object: Expr, site: Site) -> Expr {
        let root = match object.rep() {
            Rep::Object(class) => Some(self.classes.borrow().root(class)),
            _ => None,
        };
        self.identity.borrow_mut().mark(root);
        Expr::Identity {
            object: Box::new(object),
            site,
        }
    }

    /// `left is right` of `c`.
    pub(super) fn is_compare(
        &self,
        c: &ast::ExprCompare,
        left: &ast::Expr,
        right: &ast::Expr,
    ) -> Result<Expr, Error> {
        if let (ast::Expr::NoneLiteral(_), value) | (value, ast::Expr::NoneLiteral(_)) =
            (left, right)
        {
            return self.is_none(value);
        }
        // A value that the checker narrows to `None` has no reference, and
        // gets the null of the other class.
        let reference = |node: &ast::Expr, value: Expr, other: Rep| match (value.rep(), other) {
            (rep, _) if rep.class().is_some() || rep.func().is_some() => Some(value),
            (Rep::Uniform, other) if self.always_object(node) || self.never_shared(other) => {
                Some(value)
            }
            (Rep::None, Rep::Object(class) | Rep::ObjectOrNone(class)) => {
                self.coerce(value, Rep::ObjectOrNone(class))
            }
            _ => None,
        };
        let (left_value, right_value) = (self.expr(left)?, self.expr(right)?);
        // A member of an `IntEnum` or of a `StrEnum` is an object of its own,
        // and so is the value on the other side when it is the member.
        let member = |node: &ast::Expr| {
            expr_shape(self.model(), node)
                .is_some_and(|shape| self.primitive_enum_of(&shape).is_some())
        };
        // `NotImplemented` is no other value, so a uniform value is it when it
        // is the same reference. `True` and `False` are two objects, each with
        // one boxed value.
        let fixed = [&left_value, &right_value]
            .iter()
            .any(|value| matches!(value, Expr::NotImplemented) || value.rep() == Rep::Bool)
            || member(left)
            || member(right);
        let needs_test = !fixed && self.is_needs_test([(left, &left_value), (right, &right_value)]);
        let pair = if fixed || needs_test {
            let uniform = |value| self.coerce(value, Rep::Uniform);
            uniform(left_value).zip(uniform(right_value))
        } else {
            let (left_rep, right_rep) = (left_value.rep(), right_value.rep());
            reference(left, left_value, right_rep).zip(reference(right, right_value, left_rep))
        };
        let (left, right) =
            pair.ok_or_else(|| unsupported(c, "is between values that are not objects"))?;
        // An adapter is the function that it calls, as the checker sees one
        // value where the code has two. A `fixed` side is no function.
        let may_be_func = |rep: Rep| rep.func().is_some() || rep == Rep::Uniform;
        // The class `str` as a function is an adapter too.
        let may_be_class = |rep: Rep| {
            may_be_func(rep) || rep.class().is_some_and(|class| self.is_type_copy(class))
        };
        let (l, r) = (left.rep(), right.rep());
        Ok(if needs_test {
            self.uniform_is(left, right, self.site(c.range()))
        } else if !fixed && (may_be_func(l) && may_be_class(r) || may_be_class(l) && may_be_func(r))
        {
            let unwrap = |value| {
                let value = self.coerce(value, Rep::Uniform).expect("a uniform value");
                Expr::Unwrap(Box::new(value))
            };
            Expr::Is(Box::new(unwrap(left)), Box::new(unwrap(right)))
        } else {
            Expr::Is(Box::new(left), Box::new(right))
        })
    }

    /// `value is None`.
    fn is_none(&self, value: &ast::Expr) -> Result<Expr, Error> {
        let mut value = self.expr(value)?;
        // A place that changed after the test of its type may be `None` now.
        let result = value.result_mut();
        if let Expr::Expect { value, .. } = result {
            *result = std::mem::replace(value, Expr::None);
        }
        Ok(Expr::IsNone(Box::new(value)))
    }

    /// Returns `true` if `is` of `sides`, each a node and its value, has a
    /// uniform value that may hold no object and no side that is never
    /// shared, so that [`Self::uniform_is`] gives it, `false` otherwise.
    fn is_needs_test(&self, sides: [(&ast::Expr, &Expr); 2]) -> bool {
        let maybe = |(node, value): (&ast::Expr, &Expr)| {
            value.rep() == Rep::Uniform && !self.always_object(node)
        };
        let holds = |rep: Rep| {
            matches!(rep, Rep::Uniform | Rep::None) || rep.class().is_some() || rep.func().is_some()
        };
        sides.into_iter().any(maybe)
            && (sides.iter())
                .all(|(_, value)| holds(value.rep()) && !self.never_shared(value.rep()))
    }

    /// `left is right` for two uniform values. CPython may share an `int`,
    /// a `str`, a tuple and other immutable values between equal values, in
    /// ways that the compiler does not follow, so `is` of two of them stops
    /// the program at `site`. One of them is never an object of another
    /// class.
    fn uniform_is(&self, left: Expr, right: Expr, site: Site) -> Expr {
        let found = self.classes.borrow().uniform_is;
        let func = found.unwrap_or_else(|| {
            let shared = self.shared_test();
            let reps = vec![Rep::Uniform; 2];
            let side = |i| Expr::Unwrap(Box::new(param(i, Rep::Uniform)));
            let is_shared = |i| quiet_call(shared, vec![param(i, Rep::Uniform)], Rep::Bool);
            let text = "is between two values that CPython may share";
            let body = vec![
                Stmt::If {
                    cond: Expr::logic(LogicOp::And, is_shared(0), is_shared(1)),
                    then: vec![self.limit(text, Site::Caller)],
                    else_: Vec::new(),
                },
                Stmt::Return(Some(Expr::Is(Box::new(side(0)), Box::new(side(1))))),
            ];
            let func = self.generated(reps, Rep::Bool, body);
            self.classes.borrow_mut().uniform_is = Some(func);
            func
        });
        generated_call(func, vec![left, right], Rep::Bool, site)
    }

    /// Returns `true` if CPython may keep one object for two equal objects
    /// of exactly `class`, which are immutable, `false` otherwise.
    fn is_shared_class(&self, class: ClassId) -> bool {
        self.is_tuple_like(class)
            || self.is_copy(class, PreludeClass::FrozenSet)
            || self.is_copy(class, PreludeClass::Range)
    }

    /// Returns `true` if no value of `rep` is one that CPython may share, so
    /// `is` of it needs no test, `false` otherwise.
    fn never_shared(&self, rep: Rep) -> bool {
        match rep.class() {
            Some(class) => {
                !(self.descendants(class).into_iter()).any(|class| self.is_shared_class(class))
            }
            None => rep.func().is_some(),
        }
    }

    /// The function that tells whether a uniform value is immutable and may
    /// be one object for equal values in CPython. Its code waits for a later
    /// round, which sees each class of a tuple.
    fn shared_test(&self) -> FuncId {
        let func = self.reserve_quiet(vec![Rep::Uniform], Rep::Bool);
        let shared = |this: &Self| {
            (this.made_classes().into_iter())
                .filter(|&class| this.is_shared_class(class))
                .collect::<Vec<_>>()
        };
        self.define_later(func, false, shared, |_, classes| {
            let give = |value| vec![Stmt::Return(Some(Expr::Bool(value)))];
            let value = || param(0, Rep::Uniform);
            let mut body = primitive_tests(value, |primitive| give(primitive != Rep::Bool));
            let arms = classes.into_iter().map(|class| (class, ()));
            body.push(switch(value, arms, |(), _| give(true)));
            body.extend(give(false));
            Ok(body)
        });
        func
    }

    /// Returns `true` if each value of `shape` is an object whose identity
    /// the program sees as CPython does, `false` otherwise. CPython shares
    /// an `int`, a `str`, a tuple and other immutable values between equal
    /// values in ways that the compiler does not follow, and a value of
    /// `object` may be one of them.
    fn has_identity(&self, shape: &Shape) -> bool {
        match shape {
            Shape::Union(shapes) => shapes.iter().all(|shape| self.has_identity(shape)),
            Shape::List(_)
            | Shape::Dict(..)
            | Shape::Set(_)
            | Shape::EnumMember(..)
            | Shape::Class(_)
            | Shape::SubclassOf(_) => true,
            Shape::Instance(class, _) => {
                !self.is_structural(class)
                    && !matches!(
                        class.known,
                        Some(
                            KnownClass::Object
                                | KnownClass::Tuple
                                | KnownClass::FrozenSet
                                | KnownClass::Range
                        )
                    )
                    && (self.classes_in(Some(shape.clone())).into_iter())
                        .all(|class| !self.is_tuple_like(class))
            }
            _ => false,
        }
    }
}
