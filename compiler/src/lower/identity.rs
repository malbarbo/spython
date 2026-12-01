//! The identity of an object, which `id` gives.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;
use ty_python_semantic::types::KnownClass;
use ty_python_semantic::types::lowering::{Shape, expr_shape};

use super::call::one_arg;
use super::{Error, Lowering, unsupported};
use crate::ir::{ArithOp, Expr, Rep, Site};

/// The address of an object in CPython on Linux is a multiple of 16, and
/// the `id` of an object is 16 times its identity.
const ALIGN: i32 = 16;

impl Lowering<'_, '_> {
    /// `id(x)`, 16 times the identity of the object `x`.
    pub(super) fn id(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let arg = one_arg(call, "this call of id")?;
        if !expr_shape(self.model(), arg).is_some_and(|shape| self.has_identity(&shape)) {
            return Err(unsupported(arg, "id of this type"));
        }
        let object = self.expr(arg)?;
        if !matches!(object.rep(), Rep::Object(_) | Rep::Uniform) {
            return Err(unsupported(arg, "id of this type"));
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
