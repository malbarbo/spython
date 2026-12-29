//! The members of an `Enum`: their values, their fields and the type that they
//! extend.

use ruff_python_ast as ast;
use ty_python_semantic::types::KnownClass;

use super::form::is_filler;
use super::{Classes, Declared, Field, Kind, Method};
use crate::Error;
use crate::ir::{ClassId, Expr, INT_MAX, Literal, Number, Rep};
pub(in crate::lower) use crate::ir::{
    MEMBER_NAME as NAME, MEMBER_OWN as OWN, MEMBER_VALUE as VALUE,
};
use crate::lower::big_int::small_literal;
use crate::lower::expr::is_literal;
use crate::lower::init::enum_init_unset;
use crate::lower::shapes::{ClassId as CheckerClass, ClassInfo, Shape, expr_shape};
use crate::lower::special_form::{is_conversion, is_special};
use crate::lower::{Lowering, unsupported};

/// How a flag takes a value with a bit of no member, as `_boundary_` of
/// `enum.py` says.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::lower) enum Boundary {
    /// A `Flag` raises `ValueError`.
    Strict,
    /// An `IntFlag` keeps the bit.
    Keep,
}

/// A member of an `Enum`, with its value.
pub(in crate::lower) struct Member {
    pub name: String,
    pub value: Literal,
    /// The names of the later assignments of the value in the class, which
    /// give the member too.
    pub aliases: Vec<String>,
}

impl Member {
    /// Returns `true` if the class gives the member under `name`, `false`
    /// otherwise.
    pub fn is_named(&self, name: &str) -> bool {
        self.name == name || self.aliases.iter().any(|alias| alias == name)
    }
}

/// The name of the field [`OWN`], which no attribute of the program has.
const OWN_NAME: &str = "$own";

/// The first fields of a member, whose name is a value of `name` and whose
/// value one of `value`. The member of a `StrEnum` has its `str` too, which
/// `own` tells. The fields of the `__init__` of the class come after them.
pub(super) fn member_fields(name: Rep, value: Rep, own: bool) -> Vec<Field> {
    let own = own.then_some((OWN_NAME, Rep::Str));
    (["name", "value"].into_iter().zip([name, value]))
        .chain(own)
        .map(|(name, rep)| Field::new(name.to_owned(), rep, None))
        .collect()
}

impl<'a, 'db> Lowering<'a, 'db> {
    /// The fields that the `__init__` among `methods` of `def`, an `Enum`
    /// with `members`, assigns, which CPython calls for each member when
    /// it makes the class. The checker gives them in `info`.
    pub(super) fn enum_init_fields(
        &self,
        def: &ast::StmtClassDef,
        info: &ClassInfo,
        members: &[Member],
        methods: &[Method<'a>],
    ) -> Result<Vec<Field>, Error> {
        let Some(init) = (methods.iter()).find(|method| method.def.name.as_str() == "__init__")
        else {
            return Ok(Vec::new());
        };
        // CPython calls the `__init__` of a new member for an alias too, and
        // then throws the member away.
        if members.iter().any(|member| !member.aliases.is_empty()) {
            return Err(unsupported(def, "an alias in an Enum with __init__"));
        }
        let mut fields = Vec::new();
        for attribute in &info.instance_attributes {
            let name = attribute.name.as_str();
            if ["name", "value", "_name_", "_value_"].contains(&name) {
                return Err(unsupported(
                    init.def,
                    "an __init__ that assigns the name or the value",
                ));
            }
            let Some(rep) = self.rep_of(Some(attribute.shape.clone())) else {
                return Err(self.unsupported_type(init.def, "a field of this type in an Enum"));
            };
            let shape = Some(attribute.shape.clone());
            fields.push(Field::new(attribute.name.clone(), rep, shape));
        }
        let names: Vec<&str> = ["name", "value"]
            .into_iter()
            .chain(fields.iter().map(|field| field.name.as_str()))
            .collect();
        if !enum_init_unset(init.def, &names)?.is_empty() {
            return Err(unsupported(
                init.def,
                "an __init__ of an Enum that may leave a field without a value",
            ));
        }
        Ok(fields)
    }

    /// The base of each `IntEnum` and `IntFlag`, which the first call
    /// declares. It has the fields of a member of an `IntEnum`, and no
    /// object of its own. A pseudo-member of an `IntFlag` may have no name.
    pub(super) fn int_member(&self) -> ClassId {
        let fields = member_fields(Rep::StrOrNone, Rep::Int, false);
        self.member_base(|classes| &mut classes.int_member, fields)
    }

    /// The base of each `StrEnum`, which the first call declares. It has
    /// the fields of a member of a `StrEnum`, and no object of its own.
    pub(super) fn str_member(&self) -> ClassId {
        let fields = member_fields(Rep::Str, Rep::Str, true);
        self.member_base(|classes| &mut classes.str_member, fields)
    }

    /// The base of members in `slot` of the classes, which the first call
    /// declares with `fields`.
    fn member_base(
        &self,
        slot: for<'c> fn(&'c mut Classes<'a, 'db>) -> &'c mut Option<ClassId>,
        fields: Vec<Field>,
    ) -> ClassId {
        let mut classes = self.classes.borrow_mut();
        if let Some(class) = *slot(&mut classes) {
            return class;
        }
        let id = classes.add(Declared::new(Kind::Enum, fields));
        *slot(&mut classes) = Some(id);
        id
    }

    /// Returns `true` if `class` is a `StrEnum`, whose members are `str`s,
    /// `false` otherwise.
    pub(in crate::lower) fn is_str_enum(&self, class: ClassId) -> bool {
        self.has_member_base(class, self.classes.borrow().str_member)
    }

    /// Returns `true` if `class` is an `IntEnum`, whose members are `int`s,
    /// `false` otherwise.
    pub(in crate::lower) fn is_int_enum(&self, class: ClassId) -> bool {
        self.has_member_base(class, self.classes.borrow().int_member)
    }

    /// Returns `true` if `base`, a base of members, is the base of `class`,
    /// `false` otherwise.
    fn has_member_base(&self, class: ClassId, base: Option<ClassId>) -> bool {
        base.is_some() && self.classes.borrow().get(class).base == base
    }

    /// The `IntEnum` or the `StrEnum` of a value of `shape`, a member or an
    /// object of the class, and `None` for another shape. A member of such
    /// a class is an `int` or a `str` of the program.
    pub(in crate::lower) fn primitive_enum_of(&self, shape: &Shape) -> Option<ClassId> {
        (self.class_of_shape(shape))
            .filter(|class| self.is_int_enum(*class) || self.is_str_enum(*class))
    }

    /// The `IntEnum` of a value of `shape`, a member or an object of the
    /// class, and `None` for another shape.
    pub(in crate::lower) fn int_enum_of(&self, shape: &Shape) -> Option<ClassId> {
        self.class_of_shape(shape)
            .filter(|class| self.is_int_enum(*class))
    }

    /// The members of `def` in the order of the class, together with its
    /// methods and its base, `Enum`, `IntEnum`, `StrEnum`, `Flag` or
    /// `IntFlag`, when `def` has the form of an `Enum` that the compiler
    /// takes. `mro` and `checked` are what the checker gives for the class.
    pub(super) fn enum_members(
        &self,
        def: &'a ast::StmtClassDef,
        mro: &[CheckerClass],
        checked: Option<&[(String, Shape)]>,
    ) -> Result<(Vec<Member>, Vec<Method<'a>>, KnownClass), Error> {
        // The `mro` of an `IntEnum` has `int`, `ReprEnum` and `Enum` after
        // the base, and the one of a `StrEnum` has `str` in place of `int`.
        let known = match mro.get(1).and_then(|base| base.known) {
            Some(KnownClass::Enum) if mro.len() == 3 => Some(KnownClass::Enum),
            Some(KnownClass::Flag) if mro.len() == 4 => Some(KnownClass::Flag),
            Some(known @ (KnownClass::IntEnum | KnownClass::StrEnum | KnownClass::IntFlag)) => {
                Some(known)
            }
            _ => None,
        };
        let known = known.filter(|known| {
            def.type_params.is_none()
                && def.arguments.as_deref().is_some_and(|arguments| {
                    match (&*arguments.args, &*arguments.keywords) {
                        ([base], []) => self.names_known(def, base, *known),
                        _ => false,
                    }
                })
        });
        let Some(known) = known else {
            return Err(unsupported(
                def,
                "a class other than a dataclass or an Enum",
            ));
        };
        let flag = matches!(known, KnownClass::Flag | KnownClass::IntFlag);
        let int = matches!(known, KnownClass::IntEnum | KnownClass::IntFlag);
        let str = known == KnownClass::StrEnum;
        let mut members: Vec<Member> = Vec::new();
        let mut methods = Vec::new();
        let mut greatest: Option<i32> = None;
        for (i, stmt) in def.body.iter().enumerate() {
            let (target, value) = match stmt {
                ast::Stmt::FunctionDef(method) if self.is_overload(method) => continue,
                // The class `Enum` defines the special methods. The
                // `__init__` of an `Enum` gives each member fields.
                ast::Stmt::FunctionDef(method)
                    if is_special(&method.name)
                        && !is_conversion(&method.name)
                        && !(method.name.as_str() == "__init__" && known == KnownClass::Enum) =>
                {
                    return Err(unsupported(method, "a special method in an Enum"));
                }
                // A value of an `IntEnum` or of a `StrEnum` writes itself as
                // an `int` or a `str` wherever the program does not know its
                // class.
                ast::Stmt::FunctionDef(method) if (int || str) && is_special(&method.name) => {
                    let what = match int {
                        true => "a special method in an IntEnum",
                        false => "a special method in a StrEnum",
                    };
                    return Err(unsupported(method, what));
                }
                ast::Stmt::FunctionDef(method) => {
                    self.push_method(&mut methods, method)?;
                    continue;
                }
                _ if is_filler(i, stmt) => continue,
                ast::Stmt::Assign(ast::StmtAssign { targets, value, .. }) => match &**targets {
                    [ast::Expr::Name(target)] if !target.id.starts_with('_') => (target, value),
                    _ => return Err(unsupported(stmt, "this target in an Enum")),
                },
                _ => return Err(unsupported(stmt, "this statement in an Enum")),
            };
            // CPython raises `ValueError` when it makes the class.
            if target.id.as_str() == "mro" {
                return Err(unsupported(stmt, "a member of an Enum with the name mro"));
            }
            if let Some(literal) = large_literal(value) {
                return Err(unsupported(literal, "an int that does not fit in 31 bits"));
            }
            let value = match &**value {
                ast::Expr::Call(call)
                    if call.arguments.is_empty()
                        && self.names_known(def, &call.func, KnownClass::Auto) =>
                {
                    auto_value(call, target.id.as_str(), (str, flag), greatest)?
                }
                // `self.expr` folds the minus of a literal. `StrEnum` takes
                // only a `str`.
                literal if is_int_literal(literal) && !str => self.expr(value)?,
                // `IntEnum` converts a `str` to an `int`.
                literal if literal.is_string_literal_expr() && !int && !flag => self.expr(value)?,
                ast::Expr::Tuple(tuple)
                    if !int
                        && !str
                        && !flag
                        && tuple
                            .elts
                            .iter()
                            .all(|item| is_literal(item) || item.is_string_literal_expr()) =>
                {
                    // The tuple has the class of its type in the program,
                    // whose items may be uniform values.
                    let Some(class) = self
                        .rep_of(expr_shape(self.model(), &**value))
                        .and_then(|rep| self.fixed_tuple(rep))
                    else {
                        return Err(unsupported(&**value, "a member of an Enum with this value"));
                    };
                    let reps = self.field_reps(class);
                    let fields = (tuple.elts.iter().zip(reps))
                        .map(|(item, rep)| {
                            let item = self.expr(item)?;
                            Ok(self.coerce(item, rep).expect("a literal in its item"))
                        })
                        .collect::<Result<Vec<_>, Error>>()?;
                    self.new_tuple(class, fields)
                }
                _ => return Err(unsupported(&**value, "a member of an Enum with this value")),
            };
            let value = literal_of(value);
            if let Literal::Int(n) = value {
                greatest = Some(greatest.map_or(n, |greatest| greatest.max(n)));
                // The masks of `enum.py` take a negative member as an
                // endless run of bits.
                if flag && n < 0 {
                    return Err(unsupported(stmt, "a negative member of a Flag"));
                }
            }
            if let Some(first) = members.first()
                && first.value.rep() != value.rep()
            {
                return Err(unsupported(stmt, "an Enum with values of two types"));
            }
            if members.iter().any(|member| member.is_named(&target.id)) {
                return Err(unsupported(
                    stmt,
                    "two members of an Enum with the same name",
                ));
            }
            // A later name of a value is another name of the member.
            if let Some(member) = members.iter_mut().find(|member| member.value == value) {
                member.aliases.push(target.id.to_string());
                continue;
            }
            members.push(Member {
                name: target.id.to_string(),
                value,
                aliases: Vec::new(),
            });
        }
        // The checker has no members for an `Enum` without them.
        let checked = checked.unwrap_or_default();
        let agrees = checked.len() == members.len()
            && (checked.iter().zip(&members)).all(|((name, shape), member)| {
                *name == member.name && agrees(shape, &member.value)
            });
        // The checker reasons about another Enum when it computes a value
        // otherwise.
        if !agrees {
            return Err(unsupported(
                def,
                "an Enum whose values the checker computes otherwise",
            ));
        }
        // `_iter_member_` of `enum.py` finds the member of each bit of a
        // value, and a bit that only a member of more bits has gives `None`
        // there, which the prelude does not follow.
        if flag {
            let bits = |single: bool| {
                (members.iter())
                    .filter_map(|member| match member.value {
                        Literal::Int(n) if !single || n.count_ones() == 1 => Some(n),
                        _ => None,
                    })
                    .fold(0, |mask, n| mask | n)
            };
            if bits(false) != bits(true) {
                return Err(unsupported(
                    def,
                    "a Flag with a bit that only a member of more bits has",
                ));
            }
        }
        Ok((members, methods, known))
    }
}

/// The value that `call`, an `auto()` of the member `target`, gives after
/// the members whose greatest value is `greatest`. `StrEnum` gives the name
/// in lower case when `str` is `true`, a `Flag` gives the power of 2 above
/// `greatest` when `flag` is `true`, and `Enum` gives `greatest` plus 1.
fn auto_value(
    call: &ast::ExprCall,
    target: &str,
    (str, flag): (bool, bool),
    greatest: Option<i32>,
) -> Result<Expr, Error> {
    if str {
        return Ok(Expr::Str(target.to_lowercase()));
    }
    let next = match (greatest, flag) {
        (None, _) => Some(1),
        (Some(greatest), true) => 1i32
            .checked_shl(greatest.unsigned_abs().bit_width())
            .filter(|next| *next > 0),
        (Some(greatest), false) => greatest.checked_add(1),
    };
    let next = next.filter(|next| i64::from(*next) <= INT_MAX);
    match next {
        Some(next) => Ok(Expr::Int(next)),
        None => Err(unsupported(call, "an int that does not fit in 31 bits")),
    }
}

/// `value`, the lowered value of a member of an `Enum`, a literal or a
/// tuple of literals, as a [`Literal`].
fn literal_of(value: Expr) -> Literal {
    match value {
        Expr::Int(n) => Literal::Int(n),
        Expr::Float(x) => Literal::Float(x),
        Expr::FloatNeg(x) => match *x {
            Expr::Float(x) => Literal::Float(-x),
            _ => unreachable!("the minus of a float literal"),
        },
        Expr::Bool(b) => Literal::Bool(b),
        Expr::Str(text) => Literal::Str(text),
        // A `str` is a uniform value as it is.
        Expr::Widen { value, .. } => match literal_of(*value) {
            Literal::Int(n) => Literal::Boxed(Number::Int(n)),
            Literal::Float(x) => Literal::Boxed(Number::Float(x)),
            Literal::Bool(b) => Literal::Boxed(Number::Bool(b)),
            literal => literal,
        },
        Expr::New { class, fields } => {
            Literal::Tuple(class, fields.into_iter().map(literal_of).collect())
        }
        _ => unreachable!("a literal or a tuple of literals"),
    }
}

/// Returns `true` if `shape`, the type that the checker gives the value of
/// a member, is the type of `value`, `false` otherwise.
fn agrees(shape: &Shape, value: &Literal) -> bool {
    match (shape, value) {
        (shape, Literal::Boxed(number)) => agrees(shape, &number.literal()),
        (Shape::IntLit(a), Literal::Int(b)) => *a == i64::from(*b),
        (Shape::StrLit(a), Literal::Str(b)) => a == b,
        (Shape::BoolLit(a), Literal::Bool(b)) => a == b,
        (Shape::Float, Literal::Float(_)) => true,
        (Shape::Tuple(shapes), Literal::Tuple(_, items)) => {
            shapes.len() == items.len()
                && shapes
                    .iter()
                    .zip(items)
                    .all(|(shape, item)| agrees(shape, item))
        }
        _ => false,
    }
}

/// Returns `true` if `expr` is an `int` literal, or the minus of one,
/// `false` otherwise.
fn is_int_literal(expr: &ast::Expr) -> bool {
    signed_literal(expr).is_some()
}

/// The `int` literal of `expr`, or of its minus, and `true` for a minus.
fn signed_literal(expr: &ast::Expr) -> Option<(&ast::Int, bool)> {
    match expr {
        ast::Expr::UnaryOp(ast::ExprUnaryOp {
            op: ast::UnaryOp::USub,
            operand,
            ..
        }) => match signed_literal(operand)? {
            (value, false) => Some((value, true)),
            _ => None,
        },
        ast::Expr::NumberLiteral(ast::ExprNumberLiteral {
            value: ast::Number::Int(value),
            ..
        }) => Some((value, false)),
        _ => None,
    }
}

/// The first `int` literal of `value`, the value of a member or a tuple,
/// that does not fit in 31 bits.
fn large_literal(value: &ast::Expr) -> Option<&ast::Expr> {
    match value {
        ast::Expr::Tuple(tuple) => tuple.elts.iter().find_map(large_literal),
        value => {
            let (int, negative) = signed_literal(value)?;
            small_literal(int, negative).is_none().then_some(value)
        }
    }
}
