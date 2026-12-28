//! The classes of `Protocol` of the program. A value of a protocol is a
//! uniform value, and a protocol has no class of its own when the program
//! runs.

use std::cell::OnceCell;
use std::rc::Rc;

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};
use ty_python_semantic::HasType;

use super::build::{if_rep, param, read_held, try_switch};
use super::class::{Method, MethodKind};
use super::class_test::{PRIMITIVES, primitive_name};
use super::expr::is_literal;
use super::modules::Known;
use super::operators::{Op, inplace_method, operator_symbol};
use super::params::{check_type_params, params_of};
use super::prelude_class::PreludeClass;
use super::resolve::TypeForm;
use super::shapes::{
    Builtin, ClassId as CheckerClass, DefId, Shape, builtins_satisfying, class_info,
    class_object_satisfies, expr_shape, function_info, satisfies,
};
use super::special_form::{is_special, protocol_calls};
use super::split::HeldNode;
use super::structural::Kind;
use super::{Lowering, Unit, unsupported};
use crate::Error;
use crate::cpython::{Class, names};
use crate::ir::{ClassId, Expr, FuncTypeId, Place, Rep, Site, Stmt, VarId};

/// The refusal of an operation on a value of a protocol, when the value may
/// be of a builtin type that the compiler does not take there.
const BUILTIN_REFUSAL: &str = "this operation of a Protocol on a value of a builtin type";

/// A class of `Protocol` of the program.
pub(super) struct Protocol<'a, 'db> {
    /// The file of `def`.
    unit: &'a Unit<'a, 'db>,
    pub def: &'a ast::StmtClassDef,
    /// The class that the checker gives the protocol.
    pub class: CheckerClass,
    /// Whether the protocol has type variables. The types that satisfy it
    /// are the ones for any type arguments, so the arm of a type may never
    /// run for the arguments that a value has.
    generic: bool,
    /// What [`Lowering::satisfying`] gives, once a call needs it.
    satisfying: OnceCell<Rc<[ClassId]>>,
    /// Whether the class object of a class of the program satisfies the
    /// protocol, once an operation needs it.
    has_class_object: OnceCell<bool>,
    /// The builtin types without a class of their own whose values may be
    /// values of the protocol, with `bool` first, since a test of an `int`
    /// finds a `bool` too.
    builtins: Vec<Builtin>,
    /// The names of the methods of the protocol.
    names: Vec<String>,
    /// The builtin types of CPython that have each method of the protocol,
    /// whose copies may be values of the protocol.
    kinds: Vec<CopyKind>,
}

impl<'a> Protocol<'a, '_> {
    /// The method `name` that the body of the protocol defines.
    fn method(&self, name: &str) -> Option<&'a ast::StmtFunctionDef> {
        (self.def.body.iter())
            .filter_map(ast::Stmt::as_function_def_stmt)
            .find(|method| method.name.as_str() == name)
    }
}

/// The method that an operation calls on an object of a class, or what the
/// lowering refuses in it.
type Taken<'a> = Result<Method<'a>, &'static str>;

impl<'a, 'db> Lowering<'a, 'db> {
    /// Returns `true` if `def` names `Protocol` of `typing` among its
    /// bases, `false` otherwise.
    pub(super) fn is_protocol_def(&self, def: &ast::StmtClassDef) -> bool {
        self.bases(def).iter().any(|base| {
            self.member_before(Known::Typing, base, def.start())
                .as_deref()
                == Some("Protocol")
        })
    }

    /// Returns `true` if `def` is the statement of a protocol of the
    /// program, which [`Self::declare_protocol`] took, `false` otherwise.
    pub(super) fn is_declared_protocol(&self, def: &ast::StmtClassDef) -> bool {
        (self.protocols.borrow().iter()).any(|p| std::ptr::eq(p.def, def))
    }

    /// Returns `true` if `class` is a protocol of the program, `false`
    /// otherwise.
    pub(super) fn is_protocol(&self, class: &CheckerClass) -> bool {
        self.protocols.borrow().iter().any(|p| p.class == *class)
    }

    /// The protocol of the program whose values `expr` holds, as the
    /// checker sees them, and `None` when `expr` holds no such value.
    pub(super) fn protocol_of<T: HasType + ?Sized>(&self, expr: &T) -> Option<CheckerClass> {
        // Most programs have no protocol, and the type is then never read.
        if self.protocols.borrow().is_empty() {
            return None;
        }
        match expr_shape(self.model(), expr) {
            Some(Shape::Instance(class, _)) if self.is_protocol(&class) => Some(class),
            _ => None,
        }
    }

    /// Returns `true` if `shape` is the type of a value of a protocol of
    /// the program, `false` otherwise.
    pub(super) fn is_protocol_shape(&self, shape: &Option<Shape>) -> bool {
        matches!(shape, Some(Shape::Instance(class, _)) if self.is_protocol(class))
    }

    /// Returns `true` if `expr` reads a protocol of the program, `false`
    /// otherwise.
    pub(super) fn reads_protocol<T: HasType + ?Sized>(&self, expr: &T) -> bool {
        match expr_shape(self.model(), expr) {
            Some(Shape::Class(class)) => self.is_protocol(&class),
            _ => false,
        }
    }

    /// Declares `def`, a protocol of the module, after the checks of its
    /// form. Its global is a type form.
    pub(super) fn declare_protocol(&self, def: &'a ast::StmtClassDef) -> Result<(), Error> {
        check_type_params(def.type_params.as_deref())?;
        if self.bases(def).len() > 1 {
            return Err(unsupported(def, "a Protocol that extends another class"));
        }
        if let Some(keyword) = def.keywords().first() {
            return Err(unsupported(keyword, "this keyword of a class"));
        }
        if let Some(decorator) = def.decorator_list.first() {
            return Err(unsupported(decorator, "this decorator of a Protocol"));
        }
        for (i, stmt) in def.body.iter().enumerate() {
            match stmt {
                ast::Stmt::FunctionDef(method) => self.check_protocol_method(method)?,
                ast::Stmt::Expr(e) if i == 0 && e.value.is_string_literal_expr() => {}
                ast::Stmt::Expr(e) if e.value.is_ellipsis_literal_expr() => {}
                ast::Stmt::Pass(_) => {}
                _ => return Err(unsupported(stmt, "this statement in a Protocol")),
            }
        }
        let class = class_info(self.model(), def)
            .ok_or_else(|| unsupported(def, "this class"))?
            .id;
        let names: Vec<String> = (def.body.iter())
            .filter_map(ast::Stmt::as_function_def_stmt)
            .map(|method| method.name.to_string())
            .collect();
        let kinds = (CopyKind::ALL.into_iter())
            .filter(|kind| names.iter().all(|name| kind.has(name)))
            .collect();
        let mut builtins = builtins_satisfying(self.model(), def);
        builtins.sort_by_key(|builtin| *builtin != Builtin::Bool);
        self.protocols.borrow_mut().push(Protocol {
            unit: self.context.unit.get(),
            def,
            class,
            generic: def.type_params.is_some()
                || def.bases().iter().any(ast::Expr::is_subscript_expr),
            satisfying: OnceCell::new(),
            has_class_object: OnceCell::new(),
            builtins,
            names,
            kinds,
        });
        let name = def.name.as_str();
        self.declare_var(name, Rep::Bool, def)?;
        (self.namespace().borrow_mut().type_forms).insert(name.to_owned(), TypeForm::Other);
        Ok(())
    }

    /// Checks `method`, a method of a protocol. The `class` statement of a
    /// protocol runs the defaults of its methods, and the compiler takes
    /// only a default that runs nothing.
    fn check_protocol_method(&self, method: &ast::StmtFunctionDef) -> Result<(), Error> {
        if let Some(decorator) =
            (method.decorator_list.iter()).find(|decorator| !self.is_overload_decorator(decorator))
        {
            return Err(unsupported(decorator, "this decorator in a Protocol"));
        }
        let name = method.name.as_str();
        if is_special(name) && !protocol_calls(name) {
            return Err(unsupported(&method.name, "a special method in a Protocol"));
        }
        if let Some(default) = params_of(method)
            .filter_map(|param| param.default())
            .find(|default| !is_literal_default(default))
        {
            return Err(unsupported(default, "this default in a Protocol"));
        }
        Ok(())
    }

    /// The `class` statement of `def`, a protocol, which evaluates the type
    /// arguments of its bases and then gives its global a value.
    pub(super) fn protocol_stmt(&self, def: &ast::StmtClassDef) -> Result<Stmt, Error> {
        let reads = self.base_reads(def, Vec::new())?;
        let (var, _) = (self.global_var(def.name.as_str())).expect("the global of a protocol");
        Ok(Stmt::Assign {
            targets: vec![Place::Global(var)],
            value: Expr::block(reads, Expr::Bool(true)),
        })
    }

    /// Refuses `def`, a class of the program, when a class of `mro`, the
    /// classes that it descends from, is a protocol.
    pub(super) fn check_protocol_bases(
        &self,
        def: &ast::StmtClassDef,
        mro: &[CheckerClass],
    ) -> Result<(), Error> {
        if !mro.iter().any(|class| self.is_protocol(class)) {
            return Ok(());
        }
        let message = "a class with a Protocol as a base";
        Err(
            match def.bases().iter().find(|base| self.reads_protocol(*base)) {
                Some(base) => unsupported(base, message),
                None => unsupported(def, message),
            },
        )
    }

    /// `call`, the call of the method `attr` on `receiver`, a value of
    /// `protocol`, as the call of the method of the type of the value. The
    /// arguments run once, before the test of the type of the value, and go
    /// to the parameters of the method of a class in order, since the names
    /// of the parameters of the protocol may differ. The call is a late
    /// function, since a copy of the prelude that the lowering makes later
    /// may be a value of the protocol.
    pub(super) fn protocol_call(
        &self,
        call: &ast::ExprCall,
        attr: &ast::ExprAttribute,
        receiver: Expr,
        protocol: &CheckerClass,
    ) -> Result<Expr, Error> {
        if let Some(keyword) = call.arguments.keywords.first() {
            return Err(unsupported(
                keyword,
                "a keyword argument of a method of a Protocol",
            ));
        }
        let name = attr.attr.as_str();
        if is_special(name) {
            return Err(unsupported(
                call,
                "a call of a special method of a Protocol",
            ));
        }
        let methods = self.protocol_methods(call, protocol, name)?;
        let ret = self.result_rep(call)?;
        let nodes: Vec<&ast::Expr> = call.arguments.args.iter().collect();
        let (args, held) = self.protocol_operands(vec![receiver], &nodes)?;
        let (owned, attr, class) = (call.clone(), attr.clone(), protocol.clone());
        let refusal = "a call of this method of a Protocol on a value of a builtin type";
        self.protocol_op_with(
            call,
            (protocol, &format!("the method {name}")),
            (args, 0, ret),
            (refusal, None),
            move |this, mut operands| {
                let object = operands.swap_remove(0);
                let method = (object.rep().class())
                    .and_then(|class| methods.iter().find(|(c, _)| *c == class))
                    .map(|&(_, method)| method.map_err(|what| unsupported(&owned, what)))
                    .transpose()?;
                let nodes = owned.arguments.args.iter().collect();
                this.in_arm(
                    &owned,
                    (&class, &attr.attr),
                    (nodes, &held),
                    object,
                    |object| match method {
                        Some(method) => this.call_positional(&owned, object, method),
                        None => this.method_call_lowered(object, &owned, &attr),
                    },
                )
            },
        )
    }

    /// The method `name` of each class of the program whose objects may be
    /// values of `protocol`, for `node`, which calls or reads the method. In
    /// the library, a class whose method the operation does not take has
    /// what the lowering refuses, for its arm.
    fn protocol_methods(
        &self,
        node: &impl Ranged,
        protocol: &CheckerClass,
        name: &str,
    ) -> Result<Vec<(ClassId, Taken<'a>)>, Error> {
        (self.satisfying(protocol).iter())
            .map(|&class| {
                let what = match self.method(class, name) {
                    // A field or a method that the compiler writes, as
                    // `_asdict` of a `NamedTuple`, may satisfy the protocol.
                    None => "a method of a Protocol that a class has without a def",
                    Some(method) if method.kind != MethodKind::Instance => {
                        "a method of a Protocol that a class has as a decorated method"
                    }
                    Some(method) => return Ok((class, Ok(method))),
                };
                match self.in_library() {
                    true => Ok((class, Err(what))),
                    false => Err(unsupported(node, what)),
                }
            })
            .collect()
    }

    /// The value of `attr`, a read of a method of a value of `protocol`. It
    /// is the bound method of the class of the value.
    pub(super) fn protocol_method(
        &self,
        attr: &ast::ExprAttribute,
        protocol: &CheckerClass,
    ) -> Result<Expr, Error> {
        let ret = (self.rep_of(expr_shape(self.model(), attr)))
            .ok_or_else(|| unsupported(attr, "a method of this kind as a value"))?;
        self.protocol_methods(attr, protocol, &attr.attr)?;
        let object = self.uniform(self.expr(&attr.value)?);
        let what = format!("the method {}", attr.attr);
        self.protocol_unary(
            attr,
            (protocol, &what),
            (object, ret),
            |this, attr, object| {
                let class = object.rep().class();
                let method = class.and_then(|class| Some((class, this.method(class, &attr.attr)?)));
                let (class, method) = method.ok_or_else(|| {
                    this.unsupported_type_of(attr, "a method of this type as a value", &*attr.value)
                })?;
                this.bound_method(attr, object, class, method)
            },
        )
    }

    /// The type of the value of `def`, a method of a value of `receiver`,
    /// a protocol of the program or an `Iterator`. `None` for a value of
    /// another type, and for a method that has no value.
    pub(super) fn protocol_method_type(&self, receiver: &Shape, def: &DefId) -> Option<FuncTypeId> {
        let Shape::Instance(class, _) = receiver else {
            return None;
        };
        if self.structural_kind(class) == Some(Kind::Iterator) && def.name == "__next__" {
            return Some(self.next_type());
        }
        if !self.is_protocol(class) || (is_special(&def.name) && def.name != "__next__") {
            return None;
        }
        let (unit, node) = self.with_protocol(class, |p| Some((p.unit, p.method(&def.name)?)))?;
        if params_of(node).any(|param| !param.kind.takes_position() || param.default().is_some()) {
            return None;
        }
        let info = function_info(unit.model, node)?;
        let params = (info.params.into_iter().skip(1))
            .map(|param| self.rep_of(Some(param.shape)))
            .collect::<Option<_>>()?;
        Some(self.func_type(params, self.value_rep(Some(info.ret))?))
    }

    /// The rep of the value of `node` by the type that the checker gives
    /// it, which an operation that tests the type of its operands gives.
    pub(super) fn result_rep<T: HasType + Ranged>(&self, node: &T) -> Result<Rep, Error> {
        self.value_rep(expr_shape(self.model(), node))
            .ok_or_else(|| self.unsupported_type(node, "a value of this type"))
    }

    /// The protocol of the program of `value`, the lowered `node`, when it
    /// is a uniform value of one, and `None` otherwise.
    pub(super) fn protocol_value(&self, value: &Expr, node: &ast::Expr) -> Option<CheckerClass> {
        (value.rep() == Rep::Uniform)
            .then(|| self.protocol_of(node))
            .flatten()
    }

    /// Returns `true` if a value of `operands`, each lowered beside its
    /// node, is a value of a protocol, `false` otherwise.
    pub(super) fn has_protocol_operand(&self, operands: [(&Expr, &ast::Expr); 2]) -> bool {
        (operands.iter()).any(|(value, node)| self.protocol_value(value, node).is_some())
    }

    /// `left op right` at `node`, or `left op= right` when `augmented`
    /// holds, as a value of `ret`, where an operand is a value of a
    /// protocol, each operand lowered beside its node. The arm of each type
    /// of that operand gives the operator as `lower` does, which takes
    /// apart the other operand when it is a value of a protocol too. Two
    /// builtin types without the operator, as an `int` and a `str` for `+`,
    /// raise the `TypeError` of CPython.
    pub(super) fn protocol_arith(
        &self,
        node: &impl Ranged,
        (op, augmented): (ast::Operator, bool),
        [(left, left_node), (right, right_node)]: [(Expr, &ast::Expr); 2],
        ret: Rep,
        lower: impl Fn(&Self, Expr, Expr) -> Result<Expr, Error> + 'a,
    ) -> Result<Expr, Error> {
        let (at, protocol) = match self.protocol_value(&left, left_node) {
            Some(protocol) => (0, protocol),
            None => (
                1,
                (self.protocol_value(&right, right_node)).expect("an operand of a protocol"),
            ),
        };
        // The checker gives the target the result of the method of the
        // protocol, as `__add__`, and a class of the program with the method
        // of the assignment, as `__iadd__`, may give a value of another type.
        // The method of the assignment of a builtin type gives a value of its
        // type, as the other method does.
        let inplace = inplace_method(op);
        if augmented
            && at == 0
            && !self.declares(&protocol, inplace)
            && (self.satisfying(&protocol).iter())
                .any(|&class| self.method(class, inplace).is_some())
        {
            return Err(unsupported(
                node,
                "an augmented assignment of a Protocol without the method of the assignment that a class has",
            ));
        }
        let range = node.range();
        self.protocol_op(
            node,
            (&protocol, &operator_symbol(op, augmented)),
            (vec![left, right], at, ret),
            move |this, operands| {
                let Ok(operands) = <[Expr; 2]>::try_from(operands) else {
                    unreachable!("an operator has two operands");
                };
                this.arith_arm(range, (op, augmented), operands, ret, &lower)
            },
        )
    }

    /// The operator of [`Self::protocol_arith`] on `left` and `right`, the
    /// values of an arm.
    fn arith_arm(
        &self,
        range: TextRange,
        (op, augmented): (ast::Operator, bool),
        [left, right]: [Expr; 2],
        ret: Rep,
        lower: &dyn Fn(&Self, Expr, Expr) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        let site = self.site(range);
        let types = [left.rep(), right.rep()].map(|rep| self.builtin_type(rep));
        if let [Some(x), Some(y)] = types {
            if builtins_have(op, augmented, x, y) {
                // Two copies that the lowering does not take together, as a
                // list of `int` and a `str` for `+=`, stop the program when
                // it runs.
                return Ok(lower(self, left, right).unwrap_or_else(|_| {
                    let what = format!(
                        "{} on these values of the types {} and {}",
                        operator_symbol(op, augmented),
                        x.name(),
                        y.name(),
                    );
                    self.raising(self.limit_unsupported(&what, site), ret)
                }));
            }
            let text = self.type_error_text(range, (op, augmented), (x, y), [left, right])?;
            let raise = self.raise_builtin(Class::TypeError, Some(text), site);
            return Ok(self.raising(raise, ret));
        }
        let mut stmts = Vec::new();
        let held = [left, right].map(|value| self.hold_value(&mut stmts, value));
        let operands = || held.map(read_held);
        let [left, right] = operands();
        let reps = [left.rep(), right.rep()];
        let error = match lower(self, left, right) {
            Ok(value) => return Ok(Expr::block(stmts, value)),
            Err(error) => error,
        };
        // The other operand of a builtin value may be of a type variable,
        // whose type the test finds: a number, a `str` or a value of the
        // type of the builtin one.
        let other = match (types, reps, held) {
            ([Some(_), None], [own, Rep::Uniform], [_, other]) => Some((own, other, false)),
            ([None, Some(_)], [Rep::Uniform, own], [other, _]) => Some((own, other, true)),
            _ => None,
        };
        if let Some((own, other, is_left)) = other {
            let own = matches!(own, Rep::Object(_)).then_some(own);
            let symbol = operator_symbol(op, augmented);
            let what = format!("{symbol} with an operand of the type");
            let limit = self.limit_of_type(&range, &what, read_held(other))?;
            let mut value = self.raising(limit, ret);
            // The last test of the loop is the first that runs.
            for rep in own.into_iter().chain(PRIMITIVES.into_iter().rev()) {
                let test = self.rep_test(other, rep);
                let [left, right] = operands();
                let other = self.narrow(read_held(other), rep, site);
                let operands = match is_left {
                    true => [other, right],
                    false => [left, other],
                };
                let arm = self.arith_arm(range, (op, augmented), operands, ret, lower)?;
                let arm = (self.convert_in_arm(arm, ret))
                    .ok_or_else(|| unsupported(&range, "results of two types"))?;
                value = Expr::IfElse {
                    cond: Box::new(test),
                    then: Box::new(arm),
                    else_: Box::new(value),
                };
            }
            return Ok(Expr::block(stmts, value));
        }
        if !reps.iter().any(|rep| matches!(rep, Rep::Object(_))) {
            return Err(error);
        }
        // The lowering refuses some operands of an object of a class of the
        // program that CPython takes, as an operand of another type than the
        // one of the method, and the protocol of the prelude finds the
        // methods when the program runs.
        let function = if augmented { "inplace_op" } else { "binary_op" };
        let value = self.operator_call(
            &range,
            (function, Op::Arith(op)),
            operands().map(|value| (self.uniform(value), None)),
            (Rep::Uniform, site),
        )?;
        // A reflected method may give a value of another type than the one
        // that the checker sees.
        let value = match ret {
            Rep::Uniform => value,
            _ if self.holds(Rep::Uniform, ret) => Expr::Expect {
                value: Box::new(value),
                rep: ret,
                text: "the method gives a value of another type".to_owned(),
                site,
            },
            _ => {
                return Err(unsupported(
                    &range,
                    "an operator with a result of this type",
                ));
            }
        };
        Ok(Expr::block(stmts, value))
    }

    /// `raise`, a statement that raises, as a value of `ret` that never
    /// comes.
    pub(super) fn raising(&self, raise: Stmt, ret: Rep) -> Expr {
        Expr::block(vec![raise], self.as_rep(self.uniform(Expr::None), ret))
    }

    /// The text of the `TypeError` of CPython for the operator `op`, or
    /// `op=` when `augmented` holds, on `operands` of the builtin types `x`
    /// and `y`, which do not have it. A `str`, a list and a tuple give the
    /// message of their concatenation and of their repetition, and the
    /// `+=` of a list and the `|=` of a `dict` the one of `extend` and of
    /// `update`.
    fn type_error_text(
        &self,
        range: TextRange,
        (op, augmented): (ast::Operator, bool),
        (x, y): (BuiltinType, BuiltinType),
        [left, right]: [Expr; 2],
    ) -> Result<Expr, Error> {
        let call = |name: &str, args: Vec<Expr>| {
            self.prelude_call_at(&range, ("operators", name), args, Site::Caller)
        };
        let iterable_left = matches!(
            (op, x),
            (ast::Operator::Add, BuiltinType::Copy(CopyKind::List))
                | (ast::Operator::BitOr, BuiltinType::Copy(CopyKind::Dict))
        );
        if augmented && iterable_left {
            return call("not_iterable", vec![self.uniform(right)]);
        }
        match op {
            ast::Operator::Add if x.repeats() => call(
                "cannot_concatenate",
                vec![self.uniform(left), self.uniform(right)],
            ),
            // The `*=` of a type that is a sequence without a repetition,
            // as a `dict`, does not try the other operand.
            ast::Operator::Mult if x.repeats() => call("cannot_repeat", vec![self.uniform(right)]),
            ast::Operator::Mult if y.repeats() && !(augmented && x.is_sequence()) => {
                call("cannot_repeat", vec![self.uniform(left)])
            }
            _ => {
                let symbol = Expr::Str(operator_symbol(op, augmented));
                call(
                    "unsupported",
                    vec![symbol, self.uniform(left), self.uniform(right)],
                )
            }
        }
    }

    /// The builtin type of a value of `rep`, and `None` for an object of a
    /// class of the program or a uniform value.
    fn builtin_type(&self, rep: Rep) -> Option<BuiltinType> {
        match rep {
            Rep::Bool | Rep::Int => Some(BuiltinType::Integral),
            Rep::Float => Some(BuiltinType::Float),
            Rep::Str => Some(BuiltinType::Str),
            Rep::Object(class) => self.copy_kind(class).map(BuiltinType::Copy),
            _ => None,
        }
    }

    /// The operands of an operation on a value of a protocol, `leading`
    /// and then the values of `nodes`, each lowered, together with the node
    /// of each operand of `nodes` for [`Self::substituting`] in an arm of
    /// [`Self::protocol_op`]. A constant runs nothing and lowers again in
    /// each arm, and `None` goes as `None`.
    pub(super) fn protocol_operands(
        &self,
        leading: Vec<Expr>,
        nodes: &[&ast::Expr],
    ) -> Result<(Vec<Expr>, Vec<HeldNode>), Error> {
        let mut values = leading;
        let mut held = Vec::new();
        for node in nodes.iter().filter(|node| !is_literal_default(node)) {
            let value = self.expr(node)?;
            let at = values.len();
            let rep = (value.rep() != Rep::None).then(|| value.rep());
            held.push((
                node.range(),
                rep.map(|rep| (Place::Local(VarId::new(at)), rep)),
            ));
            values.push(value);
        }
        Ok((values, held))
    }

    /// The value that `lower` gives for `node`, an operation of the method
    /// `name` of `protocol`, in the arm of the type of `object`. `held` has
    /// the other operands, `nodes`, as [`Self::protocol_operands`] gives
    /// them. A method of a class of the program takes the operands of a
    /// generic protocol as values of the types of its own parameters, which
    /// the checker knows only for the type arguments of the value.
    pub(super) fn in_arm(
        &self,
        node: &impl Ranged,
        (protocol, name): (&CheckerClass, &str),
        (nodes, held): (Vec<&ast::Expr>, &[HeldNode]),
        object: Expr,
        lower: impl FnOnce(Expr) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        let Some(params) = self.arm_params(protocol, name, object.rep(), nodes.len()) else {
            let (stmts, held) = match (name, nodes.first()) {
                ("__getitem__" | "__setitem__" | "__delitem__", Some(index)) => {
                    self.index_in_arm(object.rep(), index, held)
                }
                _ => (Vec::new(), held.to_vec()),
            };
            let value = self.substituting(node, &held, || lower(object))?;
            return Ok(Expr::block(stmts, value));
        };
        let mut stmts = Vec::new();
        let mut converted = Vec::new();
        for (operand, rep) in nodes.into_iter().zip(params) {
            let value = match held.iter().find(|(range, _)| *range == operand.range()) {
                Some((_, held)) => read_held(*held),
                None => self.expr(operand)?,
            };
            let value = match rep {
                Some(rep) => (self.convert_in_arm(value, rep))
                    .ok_or_else(|| self.unsupported_type(operand, "an argument of this type"))?,
                None => value,
            };
            converted.push((operand.range(), self.hold_value(&mut stmts, value)));
        }
        let value = self.substituting(node, &converted, || lower(object))?;
        Ok(Expr::block(stmts, value))
    }

    /// `held`, which has the value of `index`, the index of an item of a
    /// value of `object`, with the statements that hold the new value. An
    /// index of a type variable is an `int` for a builtin sequence.
    fn index_in_arm(
        &self,
        object: Rep,
        index: &ast::Expr,
        held: &[HeldNode],
    ) -> (Vec<Stmt>, Vec<HeldNode>) {
        let sequence = match self.builtin_type(object) {
            Some(BuiltinType::Str) => true,
            Some(BuiltinType::Copy(kind)) => {
                matches!(kind, CopyKind::List | CopyKind::Tuple | CopyKind::Range)
            }
            _ => false,
        };
        // A node of `int` has a conversion of its own.
        if !sequence || self.is_int_only(index) {
            return (Vec::new(), held.to_vec());
        }
        let mut stmts = Vec::new();
        let held = (held.iter())
            .map(|&(range, held)| {
                if range != index.range() {
                    return (range, held);
                }
                let value = self.uniform(read_held(held));
                let text = "the compiler does not take an index of this type".to_owned();
                let value = self.expect_numbers(value, vec![Rep::Int], text, self.site(range));
                let value = self.narrow(value, Rep::Int, Site::Caller);
                (range, self.hold_value(&mut stmts, value))
            })
            .collect();
        (stmts, held)
    }

    /// The reps of the parameters that take `count` operands of the method
    /// `name` of `protocol` in the arm of a value of `object`, with `None`
    /// for an operand without a parameter. The whole is `None` when the arm
    /// takes the operands as they are: in a protocol that is not generic,
    /// and for a type that is neither a class of the program nor a function.
    fn arm_params(
        &self,
        protocol: &CheckerClass,
        name: &str,
        object: Rep,
        count: usize,
    ) -> Option<Vec<Option<Rep>>> {
        if !self.with_protocol(protocol, |p| p.generic) {
            return None;
        }
        let (params, item) = if let Rep::Func(ty) = object {
            (self.func_type_of(ty).params, None)
        } else {
            let class = (object.class()).filter(|&class| self.prelude_file(class).is_none())?;
            let method = self.method(class, name)?;
            let funcs = self.funcs.borrow();
            let sig = funcs.get(method.func());
            let rest = sig.rest();
            let item = rest.map(|rest| self.any_tuple_item_rep(self.rest_class(sig, rest)));
            let params = sig.params.get(1..rest.unwrap_or(sig.params.len()));
            (params.expect("a method has self").to_vec(), item)
        };
        let reps = params.into_iter().map(Some).chain(std::iter::repeat(item));
        Some(reps.take(count).collect())
    }

    /// `value`, the value of an assignment to an item of a value of
    /// `protocol`, as the `__setitem__` of the class of `object`, the rep of
    /// the value of the arm, takes it, in the way of [`Self::in_arm`]. `None`
    /// tells that the method does not take the value.
    pub(super) fn item_in_arm(
        &self,
        protocol: &CheckerClass,
        object: Rep,
        value: Expr,
    ) -> Option<Expr> {
        let params = self.arm_params(protocol, "__setitem__", object, 2);
        match params.as_deref() {
            Some([_, Some(rep)]) => self.convert_in_arm(value, *rep),
            _ => Some(value),
        }
    }

    /// `value` as a value of `rep` in the arm of a type of a generic
    /// protocol, and `None` when no conversion gives it. The code of the arm
    /// may never run, so a value of any other rep goes through a uniform
    /// value.
    fn convert_in_arm(&self, value: Expr, rep: Rep) -> Option<Expr> {
        let from = value.rep();
        if from == Rep::Uniform || self.holds(rep, from) {
            return self.coerce_or_narrow(value, rep, Site::Caller);
        }
        if rep == Rep::None {
            return Some(Expr::block(vec![Stmt::Expr(value)], Expr::None));
        }
        let value = self.coerce(value, Rep::Uniform)?;
        self.coerce_or_narrow(value, rep, Site::Caller)
    }

    /// The operation that `arm` gives for `args`, the lowered operands,
    /// where the operand at `at` is a value of a protocol, as a value of
    /// `ret`. `operation` is the protocol with the name of the operation in
    /// the text of a limit. The operands run once, before the test of the type of the
    /// value. The operation is a late function with an arm for each class
    /// of the program, each copy of the prelude and each builtin type whose
    /// values may be values of the protocol, since a copy that the lowering
    /// makes later may be one. `arm` takes the operands with the value of
    /// the arm at `at`, and an operand of `None` as `None`. An arm of a
    /// class of the program that does not lower refuses the program at
    /// `node`, and an arm of another type stops the program with a `Limit`.
    pub(super) fn protocol_op(
        &self,
        node: &impl Ranged,
        operation: (&CheckerClass, &str),
        operands: (Vec<Expr>, usize, Rep),
        arm: impl Fn(&Self, Vec<Expr>) -> Result<Expr, Error> + 'a,
    ) -> Result<Expr, Error> {
        self.protocol_op_with(node, operation, operands, (BUILTIN_REFUSAL, None), arm)
    }

    /// [`Self::protocol_op`] of an operation of one operand, `value`, a
    /// value of the protocol, as a value of `ret`, where `arm` takes a copy
    /// of `node` and the value of the arm.
    pub(super) fn protocol_unary<N: Clone + Ranged + 'a>(
        &self,
        node: &N,
        operation: (&CheckerClass, &str),
        (value, ret): (Expr, Rep),
        arm: impl Fn(&Self, &N, Expr) -> Result<Expr, Error> + 'a,
    ) -> Result<Expr, Error> {
        let owned = node.clone();
        self.protocol_op(
            node,
            operation,
            (vec![value], 0, ret),
            move |this, mut ops| arm(this, &owned, ops.swap_remove(0)),
        )
    }

    /// [`Self::protocol_op`] of a call with `given` arguments, when it is
    /// `Some`, which has an arm for each type of function whose values the
    /// call takes. Without `given`, a protocol that a function satisfies
    /// refuses the program at `node`.
    pub(super) fn protocol_op_with(
        &self,
        node: &impl Ranged,
        (protocol, what): (&CheckerClass, &str),
        (args, at, ret): (Vec<Expr>, usize, Rep),
        (refusal, given): (&'static str, Option<usize>),
        arm: impl Fn(&Self, Vec<Expr>) -> Result<Expr, Error> + 'a,
    ) -> Result<Expr, Error> {
        // The library does not choose the classes of the program, so one that
        // the operation does not take stops the program at a value of it.
        let library = self.in_library();
        if !library {
            self.check_class_objects(protocol)?;
        }
        let classes = self.satisfying(protocol);
        let is_primitive = |class| self.is_int_enum(class) || self.is_str_enum(class);
        if !library && classes.iter().any(|&class| is_primitive(class)) {
            return Err(unsupported(
                node,
                "an operation on a Protocol that an IntEnum or a StrEnum satisfies",
            ));
        }
        let (builtins, kinds, generic) = self.with_protocol(protocol, |p| {
            (p.builtins.clone(), p.kinds.clone(), p.generic)
        });
        // A function is a value of the protocol of `__call__` when a call
        // with the other operands gives an argument for each parameter
        // without a default. A value of a type with more defaults is a value
        // of the type with fewer, so the arms test the type with as many
        // defaults as parameters without an argument.
        if builtins.contains(&Builtin::Function) && given.is_none() {
            return Err(unsupported(node, refusal));
        }
        // Without a builtin type for the copies and without a function, the
        // arms never change.
        let late = !kinds.is_empty() || given.is_some();
        let copies = move |this: &Self| {
            if !late {
                return (Vec::new(), Vec::new());
            }
            this.reads_classes.set(true);
            let classes = (this.made_classes().into_iter())
                .filter(|&class| {
                    this.copy_kind(class)
                        .is_some_and(|kind| kinds.contains(&kind))
                })
                .collect::<Vec<_>>();
            let types = this.func_types.borrow();
            let funcs = (types.list.iter().enumerate())
                .filter(|(_, ty)| {
                    given.is_some_and(|given| {
                        ty.params.len().checked_sub(given) == Some(ty.defaults)
                    })
                })
                .map(|(i, _)| FuncTypeId::new(i))
                .collect::<Vec<_>>();
            (classes, funcs)
        };
        let found = self.reading_classes(|| copies(self));
        let reps: Vec<Rep> = args.iter().map(Expr::rep).collect();
        let site = self.site(node.range());
        let range = node.range();
        let what = what.to_owned();
        self.late_call(
            node,
            (args, ret, site),
            found,
            copies,
            move |this, (copies, funcs)| {
                let arms = (&*classes, builtins.as_slice(), copies, funcs);
                this.protocol_body(
                    (range, &what, refusal, generic, library),
                    (&reps, at, ret),
                    arms,
                    &arm,
                )
            },
        )
    }

    /// The code of the function of [`Self::protocol_op`], with an arm for
    /// each class of the program of `classes`, for each builtin type of
    /// `builtins` and for each copy of `copies`. In the
    /// `library`, a class of the program whose arm does not lower stops the
    /// program.
    fn protocol_body(
        &self,
        (node, what, refusal, generic, library): (TextRange, &str, &str, bool, bool),
        (reps, at, ret): (&[Rep], usize, Rep),
        (classes, builtins, copies, funcs): (&[ClassId], &[Builtin], Vec<ClassId>, Vec<FuncTypeId>),
        arm: &impl Fn(&Self, Vec<Expr>) -> Result<Expr, Error>,
    ) -> Result<Vec<Stmt>, Error> {
        let value = || param(at, Rep::Uniform);
        let site = self.site(node);
        let give = |object: Expr, program: bool| {
            // A tuple of a fixed length goes as a tuple of the copy of
            // `Tuple`, since the class of the tuple has no methods.
            let object = match object.rep().class() {
                Some(class) if !program && self.is_fixed_tuple(class) => self
                    .as_tuple_of(object)
                    .map(|(_, object)| object)
                    .ok_or_else(|| unsupported(&node, refusal))?,
                _ => object,
            };
            let mut object = Some(object);
            let operands = (reps.iter().enumerate())
                .map(|(i, rep)| match rep {
                    _ if i == at => object.take().expect("one value at `at`"),
                    Rep::None => Expr::None,
                    rep => param(i, *rep),
                })
                .collect();
            // A copy may take an arm that does not lower, for a method of
            // CPython that the prelude lacks or for a method of another type
            // in the same table of `names.rs`. Such an arm goes on to the
            // end of the function, which stops the program.
            let value = match arm(self, operands) {
                Ok(value) => value,
                Err(error) if program => return Err(error),
                Err(_) => return Ok(Vec::new()),
            };
            let value = match generic {
                true => self.convert_in_arm(value, ret),
                false => self.coerce_or_narrow(value, ret, Site::Caller),
            };
            let value = value.ok_or_else(|| unsupported(&node, "results of two types"))?;
            Ok::<_, Error>(vec![Stmt::Return(Some(value))])
        };
        let test = |rep, then| if_rep(value(), rep, then);
        let mut body = Vec::new();
        for ty in funcs {
            let rep = Rep::Func(ty);
            // A function of this type that the lowering does not call with
            // the operands is no value of the protocol, which the checker
            // rules out, unless the compiler does not take the call.
            let then = give(self.as_rep(value(), rep), false).unwrap_or_default();
            if !then.is_empty() {
                body.push(test(rep, then));
            }
        }
        for &builtin in builtins {
            let rep = match builtin {
                Builtin::Bool => Rep::Bool,
                Builtin::Int => Rep::Int,
                Builtin::Float => Rep::Float,
                Builtin::Str => Rep::Str,
                Builtin::Function => continue,
                Builtin::None => return Err(unsupported(&node, refusal)),
            };
            let mut then = give(self.as_rep(value(), rep), false)?;
            // The test of an `int` takes a `bool` too, so a `bool` stops
            // here and does not go on to the arm of the `int`.
            if then.is_empty() {
                let what = format!("{what} on a value of the type {}", primitive_name(rep));
                then.push(self.limit_unsupported(&what, site));
            }
            body.push(test(rep, then));
        }
        let arms = (classes.iter().map(|&class| (class, true)))
            .chain(copies.into_iter().map(|class| (class, false)));
        let switch = try_switch(value, arms, |program, object| match give(object, program) {
            Err(_) if program && library => Ok(Vec::new()),
            then => then,
        })?;
        body.push(switch);
        // An overload may give the parameter a value that is not of the
        // protocol, as a `float` of `Self`, which the checker does not see
        // when another overload comes before it.
        let what = format!("{what} on a value of the type");
        body.push(self.limit_of_type(&node, &what, value())?);
        Ok(body)
    }

    /// The builtin type of CPython of an object of `class`, a copy of the
    /// prelude, and `None` for a class of the program or another class of
    /// the prelude, whose objects the program does not see.
    fn copy_kind(&self, class: ClassId) -> Option<CopyKind> {
        let file = self.prelude_file(class);
        let program = (self.classes.borrow().get(class).program_source()).is_some();
        if program || self.is_prelude_class(class, PreludeClass::NextIter) {
            return None;
        }
        if self.is_tuple_like(class) {
            return Some(CopyKind::Tuple);
        }
        if let Some(&(_, kind)) = COPY_KINDS
            .iter()
            .find(|(copied, _)| self.is_prelude_class(class, *copied))
        {
            return Some(kind);
        }
        if self.is_iterator(class) {
            Some(CopyKind::Iterator)
        } else if self.is_type_class(class) {
            Some(CopyKind::Type)
        } else if file.is_some_and(|file| self.is_exceptions_file(file)) {
            Some(CopyKind::Exception)
        } else {
            None
        }
    }

    /// The builtin types without a class of their own whose values may be
    /// values of `protocol`.
    pub(super) fn protocol_builtins(&self, protocol: &CheckerClass) -> Vec<Builtin> {
        self.with_protocol(protocol, |p| p.builtins.clone())
    }

    /// The type of the items that a `for` takes from a value of `class`, a
    /// protocol of the program, by the type that its `__iter__` gives, and
    /// `None` for another class.
    pub(super) fn protocol_item_shape(&self, class: &CheckerClass) -> Option<Shape> {
        if !self.is_protocol(class) {
            return None;
        }
        let iter = self.with_protocol(class, |p| {
            function_info(p.unit.model, p.method("__iter__")?)
        })?;
        self.item_shape(iter.ret)
    }

    /// Returns `true` if `protocol` declares the method `name`, `false`
    /// otherwise.
    pub(super) fn declares(&self, protocol: &CheckerClass, name: &str) -> bool {
        self.with_protocol(protocol, |p| p.names.iter().any(|n| n == name))
    }

    /// What `f` gives for the protocol of the program of `class`.
    fn with_protocol<T>(&self, class: &CheckerClass, f: impl FnOnce(&Protocol<'a, 'db>) -> T) -> T {
        let protocols = self.protocols.borrow();
        f((protocols.iter())
            .find(|p| p.class == *class)
            .expect("a protocol of the program"))
    }

    /// Refuses an operation on a value of `protocol` when the class object
    /// of a class of the program satisfies it, as the one of an `Enum` does
    /// for `__len__`. The operation switches on the classes of the objects,
    /// which leave out a class object.
    fn check_class_objects(&self, protocol: &CheckerClass) -> Result<(), Error> {
        self.with_protocol(protocol, |protocol| {
            let has_class_object = protocol.has_class_object.get_or_init(|| {
                let classes = self.classes.borrow();
                self.all_classes().any(|class| {
                    classes.get(class).program_source().is_some_and(|source| {
                        class_object_satisfies(
                            (source.unit.model, source.def),
                            (protocol.unit.model, protocol.def),
                        )
                    })
                })
            });
            if *has_class_object {
                let what = "a Protocol that a class object satisfies";
                return Err(unsupported(protocol.def, what).in_file(protocol.unit.path));
            }
            Ok(())
        })
    }

    /// The classes of the program whose objects may be values of
    /// `protocol`, including the classes that descend from one of them.
    /// Every class of the program has its declaration before the first
    /// call, which comes in the code of a function or of the module.
    pub(super) fn satisfying(&self, protocol: &CheckerClass) -> Rc<[ClassId]> {
        self.with_protocol(protocol, |protocol| {
            let classes = protocol.satisfying.get_or_init(|| {
                self.all_classes()
                    .filter(|class| {
                        let classes = self.classes.borrow();
                        classes.get(*class).program_source().is_some_and(|source| {
                            satisfies(
                                (source.unit.model, source.def),
                                (protocol.unit.model, protocol.def),
                            )
                        })
                    })
                    .collect()
            });
            classes.clone()
        })
    }
}

/// The copies of the prelude that [`Lowering::copy_kind`] finds by their
/// module and class.
const COPY_KINDS: [(PreludeClass, CopyKind); 10] = [
    (PreludeClass::List, CopyKind::List),
    (PreludeClass::Dict, CopyKind::Dict),
    (PreludeClass::DictKeys, CopyKind::DictKeys),
    (PreludeClass::DictValues, CopyKind::DictValues),
    (PreludeClass::DictItems, CopyKind::DictItems),
    (PreludeClass::Set, CopyKind::Set),
    (PreludeClass::FrozenSet, CopyKind::FrozenSet),
    (PreludeClass::Range, CopyKind::Range),
    (PreludeClass::Generator, CopyKind::Generator),
    (PreludeClass::ResultGenerator, CopyKind::Generator),
];

/// The builtin type of CPython of a copy of the prelude.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CopyKind {
    Tuple,
    List,
    Dict,
    DictKeys,
    DictValues,
    DictItems,
    Set,
    FrozenSet,
    Range,
    Iterator,
    Generator,
    Type,
    Exception,
}

impl CopyKind {
    const ALL: [CopyKind; 13] = [
        CopyKind::Tuple,
        CopyKind::List,
        CopyKind::Dict,
        CopyKind::DictKeys,
        CopyKind::DictValues,
        CopyKind::DictItems,
        CopyKind::Set,
        CopyKind::FrozenSet,
        CopyKind::Range,
        CopyKind::Iterator,
        CopyKind::Generator,
        CopyKind::Type,
        CopyKind::Exception,
    ];

    /// Returns `true` if a value of the type is a value of a protocol with
    /// the method `name`, `false` otherwise. The checker takes a tuple for a
    /// protocol of `__reversed__`, as typeshed gives the method to every
    /// `Sequence`, and `reversed` of a tuple goes by its items.
    fn has(self, name: &str) -> bool {
        self.attributes().binary_search(&name).is_ok()
            || self == CopyKind::Tuple && name == "__reversed__"
    }

    /// The name of the type in CPython, or of the types that share the
    /// kind.
    fn name(self) -> &'static str {
        match self {
            CopyKind::Tuple => "tuple",
            CopyKind::List => "list",
            CopyKind::Dict => "dict",
            CopyKind::DictKeys => "dict_keys",
            CopyKind::DictValues => "dict_values",
            CopyKind::DictItems => "dict_items",
            CopyKind::Set => "set",
            CopyKind::FrozenSet => "frozenset",
            CopyKind::Range => "range",
            CopyKind::Iterator => "iterator",
            CopyKind::Generator => "generator",
            CopyKind::Type => "type",
            CopyKind::Exception => "exception",
        }
    }

    /// The names of the attributes of the type in CPython, in order.
    fn attributes(self) -> &'static [&'static str] {
        match self {
            CopyKind::Tuple => names::TUPLE_ATTRIBUTES,
            CopyKind::List => names::LIST_ATTRIBUTES,
            CopyKind::Dict => names::DICT_ATTRIBUTES,
            CopyKind::DictKeys => names::DICT_KEYS_ATTRIBUTES,
            CopyKind::DictValues => names::DICT_VALUES_ATTRIBUTES,
            CopyKind::DictItems => names::DICT_ITEMS_ATTRIBUTES,
            CopyKind::Set => names::SET_ATTRIBUTES,
            CopyKind::FrozenSet => names::FROZENSET_ATTRIBUTES,
            CopyKind::Range => names::RANGE_ATTRIBUTES,
            CopyKind::Iterator => names::ITERATOR_ATTRIBUTES,
            CopyKind::Generator => names::GENERATOR_ATTRIBUTES,
            CopyKind::Type => names::TYPE_ATTRIBUTES,
            CopyKind::Exception => names::EXCEPTION_ATTRIBUTES,
        }
    }
}

/// The builtin type of a value, for the operators of two operands.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BuiltinType {
    /// A `bool` or an `int`.
    Integral,
    Float,
    Str,
    Copy(CopyKind),
}

impl BuiltinType {
    /// The name of the type in a limit, where a `bool` is an `int`.
    fn name(self) -> &'static str {
        match self {
            BuiltinType::Integral => "int",
            BuiltinType::Float => "float",
            BuiltinType::Str => "str",
            BuiltinType::Copy(kind) => kind.name(),
        }
    }

    /// Returns `true` if the type has a concatenation and a repetition, as
    /// a `str`, a list and a tuple, `false` otherwise.
    fn repeats(self) -> bool {
        matches!(
            self,
            BuiltinType::Str | BuiltinType::Copy(CopyKind::List | CopyKind::Tuple)
        )
    }

    /// Returns `true` if CPython gives the type the methods of a sequence,
    /// as `in` and `len`, `false` otherwise.
    fn is_sequence(self) -> bool {
        match self {
            BuiltinType::Str => true,
            BuiltinType::Copy(kind) => !matches!(
                kind,
                CopyKind::Iterator | CopyKind::Generator | CopyKind::Type | CopyKind::Exception
            ),
            _ => false,
        }
    }
}

/// Returns `true` if CPython has the operator `op`, or `op=` when
/// `augmented` holds, between a value of `left` and one of `right`, `false`
/// otherwise. A type of the operator may raise an exception for some of
/// its values, as the `|=` of a `dict` with items that are no pairs.
fn builtins_have(
    op: ast::Operator,
    augmented: bool,
    left: BuiltinType,
    right: BuiltinType,
) -> bool {
    use BuiltinType::{Copy, Float, Integral, Str};
    let number = |t| matches!(t, Integral | Float);
    let numbers = number(left) && number(right);
    let integers = left == Integral && right == Integral;
    let sequence = |t| matches!(t, Str | Copy(CopyKind::List | CopyKind::Tuple));
    let iterable = |t| match t {
        Str => true,
        Copy(kind) => !matches!(kind, CopyKind::Type | CopyKind::Exception),
        _ => false,
    };
    let any_set = |t| matches!(t, Copy(CopyKind::Set | CopyKind::FrozenSet));
    // A view of the keys or of the items of a `dict` takes any iterable on
    // either side.
    let view = |t| matches!(t, Copy(CopyKind::DictKeys | CopyKind::DictItems));
    let sets = any_set(left) && any_set(right)
        || view(left) && iterable(right)
        || iterable(left) && view(right);
    let same = |kind| left == Copy(kind) && right == Copy(kind);
    match op {
        ast::Operator::Add => {
            numbers
                || left == Str && right == Str
                || same(CopyKind::List)
                || same(CopyKind::Tuple)
                || augmented && left == Copy(CopyKind::List) && iterable(right)
        }
        ast::Operator::Sub => numbers || sets,
        ast::Operator::Mult => {
            numbers || sequence(left) && right == Integral || left == Integral && sequence(right)
        }
        // The `%` of a `str` formats its right operand, whatever its type.
        ast::Operator::Mod => numbers || left == Str,
        ast::Operator::Div | ast::Operator::FloorDiv | ast::Operator::Pow => numbers,
        ast::Operator::BitAnd | ast::Operator::BitXor => integers || sets,
        // `int | str` of two classes is a union of types.
        ast::Operator::BitOr => {
            integers
                || sets
                || same(CopyKind::Dict)
                || same(CopyKind::Type)
                || augmented && left == Copy(CopyKind::Dict) && iterable(right)
        }
        ast::Operator::LShift | ast::Operator::RShift => integers,
        ast::Operator::MatMult => false,
    }
}

/// Returns `true` if `default` is a literal, `None` or `...`, whose
/// value runs nothing, `false` otherwise.
fn is_literal_default(default: &ast::Expr) -> bool {
    is_literal(default)
        || matches!(
            default,
            ast::Expr::StringLiteral(_) | ast::Expr::NoneLiteral(_) | ast::Expr::EllipsisLiteral(_)
        )
}
