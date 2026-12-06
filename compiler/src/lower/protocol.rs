//! The classes of `Protocol` of the program. A value of a protocol is a
//! uniform value, and a protocol has no class of its own when the program
//! runs.

use std::cell::OnceCell;

use ruff_python_ast as ast;
use ruff_text_size::Ranged;
use ty_python_semantic::HasType;
use ty_python_semantic::types::lowering::{
    Builtin, ClassId as CheckerClass, Shape, builtin_satisfies, builtins_satisfying, class_info,
    class_object_satisfies, expr_shape, satisfies,
};

use super::class::{MethodKind, generated_call, param, try_switch};
use super::tuple::is_literal;
use super::{HeldNode, Lowering, params_of, unsupported};
use crate::Error;
use crate::ir::{ClassId, Expr, Place, Rep, Stmt, VarId};

/// A class of `Protocol` of the program.
pub(super) struct Protocol<'a> {
    pub def: &'a ast::StmtClassDef,
    /// The class that the checker gives the protocol.
    pub class: CheckerClass,
    /// What [`Lowering::satisfying`] gives, once a call needs it.
    satisfying: OnceCell<Vec<ClassId>>,
}

impl<'a> Lowering<'a, '_> {
    /// Returns `true` if `def` names `Protocol` of `typing` among its
    /// bases, `false` otherwise.
    pub(super) fn is_protocol_def(&self, def: &ast::StmtClassDef) -> bool {
        def.bases().iter().any(|base| {
            let base = match base {
                ast::Expr::Subscript(subscript) => &*subscript.value,
                base => base,
            };
            self.member_before("typing", base, def.start()).as_deref() == Some("Protocol")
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
        match expr_shape(self.model(), expr) {
            Some(Shape::Instance(class, _)) if self.is_protocol(&class) => Some(class),
            _ => None,
        }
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
    /// form.
    pub(super) fn declare_protocol(&self, def: &'a ast::StmtClassDef) -> Result<(), Error> {
        let arguments = def.arguments.as_deref();
        if def.type_params.is_some()
            || arguments.is_some_and(|a| a.args.iter().any(ast::Expr::is_subscript_expr))
        {
            return Err(unsupported(def, "a generic Protocol"));
        }
        if let Some(arguments) = arguments {
            if arguments.args.len() > 1 {
                return Err(unsupported(def, "a Protocol that extends another class"));
            }
            if let Some(keyword) = arguments.keywords.first() {
                return Err(unsupported(keyword, "this keyword of a class"));
            }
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
        if let Some(builtin) = builtins_satisfying(self.model(), def).first() {
            let name = match builtin {
                Builtin::Bool => "a bool",
                Builtin::Int => "an int",
                Builtin::Float => "a float",
                Builtin::Str => "a str",
                Builtin::None => "None",
                Builtin::Function => "a function",
            };
            return Err(unsupported(
                def,
                &format!("a Protocol that {name} satisfies"),
            ));
        }
        if builtin_satisfies(self.model(), def) {
            return Err(unsupported(
                def,
                "a Protocol that a value of a builtin type satisfies",
            ));
        }
        let class = class_info(self.model(), def)
            .ok_or_else(|| unsupported(def, "this class"))?
            .id;
        self.protocols.borrow_mut().push(Protocol {
            def,
            class,
            satisfying: OnceCell::new(),
        });
        Ok(())
    }

    /// Checks `method`, a method of a protocol. The `class` statement of a
    /// protocol runs the defaults and the annotations of its methods, and
    /// the compiler takes only a default that runs nothing.
    fn check_protocol_method(&self, method: &ast::StmtFunctionDef) -> Result<(), Error> {
        if let Some(decorator) =
            (method.decorator_list.iter()).find(|decorator| !self.is_overload_decorator(decorator))
        {
            return Err(unsupported(decorator, "this decorator in a Protocol"));
        }
        let name = method.name.as_str();
        if name.starts_with("__") && name.ends_with("__") {
            return Err(unsupported(&method.name, "a special method in a Protocol"));
        }
        if let Some(default) = params_of(method)
            .filter_map(|param| param.default())
            .find(|default| !is_constant(default))
        {
            return Err(unsupported(default, "this default in a Protocol"));
        }
        Ok(())
    }

    /// The `class` statement of `def`, a protocol, which evaluates the
    /// annotations of its methods.
    pub(super) fn protocol_stmt(&self, def: &ast::StmtClassDef) -> Result<(), Error> {
        let annotations = (def.body.iter())
            .filter_map(ast::Stmt::as_function_def_stmt)
            .flat_map(|method| {
                params_of(method)
                    .filter_map(|param| param.annotation())
                    .chain(method.returns.as_deref())
            });
        self.check_annotations(annotations)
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

    /// Refuses `def`, a class of the program, when its class object
    /// satisfies a protocol of the program. A call through the protocol
    /// switches on the classes of the objects, which leave out a class
    /// object. The protocols of a module come before its classes.
    pub(super) fn check_class_object(&self, def: &ast::StmtClassDef) -> Result<(), Error> {
        let protocols = self.protocols.borrow();
        if let Some(protocol) =
            (protocols.iter()).find(|p| class_object_satisfies(self.model(), def, p.def))
        {
            return Err(unsupported(
                protocol.def,
                "a Protocol that a class object satisfies",
            ));
        }
        Ok(())
    }

    /// `call`, the call of the method `attr` on `receiver`, a value of
    /// `protocol`, as the call of the method of the class of the object.
    /// The arguments run once, before the switch on the exact class of the
    /// object, and go to the parameters of the method of the class in
    /// order, since the names of the parameters of the protocol may differ.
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
        let classes = self.satisfying(protocol);
        if classes.is_empty() {
            return Err(unsupported(
                call,
                "a call of a method of a Protocol that no class satisfies",
            ));
        }
        let name = attr.attr.as_str();
        let methods = (classes.iter())
            .map(|&class| {
                let what = match self.method(class, name) {
                    // A field or a method that the compiler writes, as
                    // `_asdict` of a `NamedTuple`, may satisfy the protocol.
                    None => "a call of a method of a Protocol that a class has without a def",
                    Some(method) if method.kind != MethodKind::Instance => {
                        "a call of a method of a Protocol that a class has as a decorated method"
                    }
                    Some(_) if self.is_int_enum(class) || self.is_str_enum(class) => {
                        "a call of a method of a Protocol that an IntEnum or a StrEnum satisfies"
                    }
                    Some(method) => return Ok((class, method)),
                };
                Err(unsupported(call, what))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let ret = self
            .value_rep(expr_shape(self.model(), call))
            .ok_or_else(|| unsupported(call, "a value of this type"))?;
        let mut args = vec![self.as_arg(receiver)];
        // An argument of `None` goes as a uniform value, and the method takes
        // the `None` itself.
        let mut held: Vec<HeldNode> = Vec::new();
        for (i, node) in call.arguments.args.iter().enumerate() {
            let value = self.expr(node)?;
            let rep = (value.rep() != Rep::None).then(|| value.rep());
            held.push((
                node.range(),
                rep.map(|rep| (Place::Local(VarId::new(i + 1)), rep)),
            ));
            args.push(self.as_arg(value));
        }
        let params = args.iter().map(Expr::rep).collect();
        let func = self.generated_in_scope(params, ret, || {
            let object = || param(0, Rep::Uniform);
            let mut switch = try_switch(object, methods.iter().copied(), |method, object| {
                let value =
                    self.substituting(call, &held, || self.call_positional(call, object, method))?;
                let value = self
                    .coerce(value, ret)
                    .ok_or_else(|| unsupported(call, "results of two types"))?;
                Ok::<_, Error>(vec![Stmt::Return(Some(value))])
            })?;
            // `satisfying` has every class whose objects reach the call.
            if let Stmt::Switch { complete, .. } = &mut switch {
                *complete = true;
            }
            Ok(vec![switch])
        })?;
        Ok(generated_call(func, args, ret, self.site(call.range())))
    }

    /// The classes of the program whose objects may be values of
    /// `protocol`, including the classes that descend from one of them.
    /// Every class of the program has its declaration before the first
    /// call, which comes in the code of a function or of the module.
    fn satisfying(&self, protocol: &CheckerClass) -> Vec<ClassId> {
        let protocols = self.protocols.borrow();
        let protocol = (protocols.iter())
            .find(|p| p.class == *protocol)
            .expect("a protocol of the program");
        let classes = protocol.satisfying.get_or_init(|| {
            self.all_classes()
                .filter(|class| {
                    let statement = self.classes.borrow().get(*class).statement;
                    self.copy_file(*class).is_none()
                        && statement.is_some_and(|def| satisfies(self.model(), def, protocol.def))
                })
                .collect()
        });
        classes.clone()
    }
}

/// Returns `true` if `default` is a literal, `None` or `...`, whose
/// value runs nothing, `false` otherwise.
fn is_constant(default: &ast::Expr) -> bool {
    is_literal(default)
        || matches!(
            default,
            ast::Expr::StringLiteral(_) | ast::Expr::NoneLiteral(_) | ast::Expr::EllipsisLiteral(_)
        )
}
