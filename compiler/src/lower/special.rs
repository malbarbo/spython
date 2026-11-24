//! The operators and the builtins that call a special method of a class of
//! the program.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;
use ty_python_semantic::types::lowering::{Shape, expr_shape};

use super::class::{generated_call, if_exact, param, try_if_exact, widen};
use super::{Lowering, TypeArg, unsupported};
use crate::Error;
use crate::cpython::Class;
use crate::ir::{ClassId, CmpOp, Expr, FuncId, LogicOp, Rep, Site, Stmt};

/// A lowered operand, with the type that the checker gives it.
pub(super) type Operand = (Expr, Option<Shape>);

impl Lowering<'_, '_> {
    /// The method of `class` that `left op right` calls with an object of
    /// the class on the left, for `op` `==` or `!=`, and `true` when the
    /// comparison is the `not` of its result. `!=` calls `__ne__`, and the
    /// `__ne__` of `object` gives the `not` of `__eq__`. `None` when the
    /// method is the one of `object`, which compares the identity of the
    /// objects.
    pub(super) fn eq_method(&self, class: ClassId, op: CmpOp) -> Option<(FuncId, bool)> {
        let method = |name| self.method_func(class, name);
        match op {
            CmpOp::Ne => method("__ne__")
                .map(|func| (func, false))
                .or_else(|| method("__eq__").map(|func| (func, true))),
            _ => method("__eq__").map(|func| (func, false)),
        }
    }

    /// The class of each object that a value of `rep` may be, where `shape`
    /// gives the type of a uniform value.
    pub(super) fn classes_of(
        &self,
        rep: Rep,
        shape: impl FnOnce() -> Option<Shape>,
    ) -> Vec<ClassId> {
        match rep {
            Rep::Object(class) | Rep::ObjectOrNone(class) => self.descendants(class),
            Rep::Uniform => self.classes_in(shape()),
            _ => Vec::new(),
        }
    }

    /// Returns `true` if `left op right` of two lowered operands, each with
    /// its node, may call a special method of the program, `false`
    /// otherwise. An order calls one when an operand is an object, and `==`
    /// and `!=` when an operand may be an object of a class with `__eq__`
    /// or `__ne__`.
    pub(super) fn calls_special(
        &self,
        (left, left_node): &(Expr, &ast::Expr),
        (right, right_node): &(Expr, &ast::Expr),
        op: CmpOp,
    ) -> bool {
        if order_methods(op).is_some() {
            return left.rep().class().is_some() || right.rep().class().is_some();
        }
        self.calls_eq(
            (left.rep(), || expr_shape(self.model(), *left_node)),
            (right.rep(), || expr_shape(self.model(), *right_node)),
            op,
        )
    }

    /// Returns `true` if `left op right` of values of the reps of `left`
    /// and `right`, each with the function of its type, is `==` or `!=` and
    /// may call a method `__eq__` or `__ne__` of the program, `false`
    /// otherwise.
    pub(super) fn calls_eq(
        &self,
        left: (Rep, impl FnOnce() -> Option<Shape>),
        right: (Rep, impl FnOnce() -> Option<Shape>),
        op: CmpOp,
    ) -> bool {
        matches!(op, CmpOp::Eq | CmpOp::Ne)
            && self
                .classes_of(left.0, left.1)
                .into_iter()
                .chain(self.classes_of(right.0, right.1))
                .any(|class| self.eq_method(class, op).is_some())
    }

    /// The comparison `c`, with `ops` and the lowered `operands`, where a
    /// pair of operands may call a special method. A chain compares each
    /// pair of operands, and stops at the first pair that is not true.
    pub(super) fn special_compare(
        &self,
        c: &ast::ExprCompare,
        ops: Vec<CmpOp>,
        operands: Vec<(Expr, &ast::Expr)>,
    ) -> Result<Expr, Error> {
        let site = self.site(c.range());
        // A value of `None` has no local of its own in a chain.
        let chain = ops.len() > 1;
        let operands: Vec<Operand> = operands
            .into_iter()
            .map(|(lowered, node)| {
                let lowered = match lowered.rep() {
                    Rep::None if chain => self
                        .coerce(lowered, Rep::Uniform)
                        .expect("a uniform value holds None"),
                    _ => lowered,
                };
                (lowered, expr_shape(self.model(), node))
            })
            .collect();
        let mut operands = operands.into_iter();
        let (first, mut shape) = operands.next().expect("a comparison has a first operand");
        if let [op] = *ops {
            let right = operands.next().expect("a comparison has a second operand");
            return self.pair_test(c, op, (first, shape), right, site);
        }
        let mut links = Vec::new();
        let mut rep = first.rep();
        for (op, (operand, operand_shape)) in ops.into_iter().zip(operands) {
            let left = (Expr::ChainLeft(rep), shape);
            let right = (Expr::ChainRight(operand.rep()), operand_shape.clone());
            rep = operand.rep();
            shape = operand_shape;
            links.push((operand, self.pair_test(c, op, left, right, site)?));
        }
        Ok(Expr::Chain {
            first: Box::new(first),
            links,
        })
    }

    /// `left op right` of a comparison `c` at `site`, a `bool`, where an
    /// operand is an object.
    fn pair_test(
        &self,
        c: &ast::ExprCompare,
        op: CmpOp,
        left: Operand,
        right: Operand,
        site: Site,
    ) -> Result<Expr, Error> {
        let object = left.0.rep().class().is_some() || right.0.rep().class().is_some();
        if order_methods(op).is_some() && object {
            return self.special_order(c, op, left, right, site);
        }
        if self.calls_eq(
            (left.0.rep(), || left.1.clone()),
            (right.0.rep(), || right.1.clone()),
            op,
        ) {
            return self.special_eq(op, left, right, site);
        }
        if order_methods(op).is_some() || !object {
            return Err(unsupported(
                c,
                "a chain of comparisons of objects and other values",
            ));
        }
        let eq = self.object_eq(left, right, site)?;
        Ok(match op {
            CmpOp::Ne => Expr::Not(Box::new(eq)),
            _ => eq,
        })
    }

    /// Returns `true` if the order `op` compares two values of `item`, the
    /// rep of the items of a list, `false` otherwise. A list compares its
    /// items, and the objects of a class need the method of `op` in every
    /// class they may have, or the reflected method in every one of them.
    pub(super) fn orders(&self, item: Rep, op: CmpOp) -> bool {
        let (name, reflected) = order_methods(op).expect("an order");
        match item {
            Rep::Int | Rep::Float | Rep::Bool | Rep::Str => true,
            Rep::Object(class) if self.is_tuple(class) => self
                .field_reps(class)
                .into_iter()
                .all(|item| self.orders(item, op)),
            Rep::Object(_) if let Some(class) = self.tuple_copy(item) => {
                self.orders(self.copy_item(class), op)
            }
            Rep::Object(class) => match self.list_item_of(item) {
                Some(item) => self.orders(item, op),
                None => {
                    let classes = self.descendants(class);
                    [name, reflected].iter().any(|name| {
                        classes
                            .iter()
                            .all(|class| self.method_func(*class, name).is_some())
                    })
                }
            },
            _ => false,
        }
    }

    /// `left op right` for an order `op` of a comparison `c` at `site`, as
    /// CPython finds it. The reflected method of the right object, as
    /// `__gt__` for `<`, comes first when its class descends from the class
    /// of the left object. Then comes the method of the left object, as
    /// `__lt__` for `<`, and the reflected method of the right object when
    /// the left one has none. The checker proves that one of them has the
    /// method.
    pub(super) fn special_order(
        &self,
        c: &ast::ExprCompare,
        op: CmpOp,
        left: Operand,
        right: Operand,
        site: Site,
    ) -> Result<Expr, Error> {
        let (name, reflected) = order_methods(op).expect("an order");
        let reps = [left.0.rep(), right.0.rep()];
        if reps
            .iter()
            .any(|rep| matches!(rep, Rep::Uniform | Rep::ObjectOrNone(_)))
        {
            return Err(unsupported(c, "an order of objects of a union"));
        }
        // The module `list` of the prelude orders two lists of the same
        // type, by the order of their items.
        if let [Rep::Object(class), Rep::Object(other)] = reps
            && class == other
            && let Some(item) = self.list_item_of(reps[0])
        {
            if !self.orders(item, op) {
                return Err(unsupported(c, "an order of lists of items of this type"));
            }
            // The function of the prelude has the name of the method, as
            // `lt` for `__lt__`.
            let name = name.trim_matches('_');
            return self.list_call_at(c, name, vec![left.0, right.0], site);
        }
        // The module `tuple` of the prelude orders two tuples of the same
        // type of variable length.
        if let [Rep::Object(class), Rep::Object(other)] = reps
            && class == other
            && self.tuple_copy(reps[0]).is_some()
        {
            return self.copy_order(c, op, left.0, right.0, site);
        }
        let has = |rep, name| {
            self.classes_of(rep, || None)
                .into_iter()
                .any(|class| self.method_func(class, name).is_some())
        };
        if reps.iter().any(|rep| self.list_class(*rep).is_some())
            && !has(reps[0], name)
            && !has(reps[1], reflected)
        {
            return Err(unsupported(c, "an order of lists of two types"));
        }
        let method = |class, name| self.method_func(class, name).map(|func| (func, false));
        self.dispatch_binary(
            (name.to_owned(), left, right, Rep::Bool, site),
            &|class| method(class, name),
            (&|class| method(class, reflected), false),
            &|left, right| self.descends(right, left),
            &|(func, _), object, other, site| self.call_operator(c, func, object, other, site),
            &|_, _| Ok(vec![Stmt::Unreachable]),
        )
    }

    /// `left op right`, for `op` `==` or `!=`, at `site`, as CPython finds
    /// it. The method of the right object comes first when its class
    /// descends from the class of the left object. Then comes the method of
    /// the left object, and the method of the right object when the left
    /// one is the one of `object`. Without either, the objects are equal
    /// when they are the same object, or objects of the same dataclass with
    /// equal fields.
    pub(super) fn special_eq(
        &self,
        op: CmpOp,
        left: Operand,
        right: Operand,
        site: Site,
    ) -> Result<Expr, Error> {
        self.eq_with(op, left, right, site, &|class| self.eq_method(class, op))
    }

    /// [`Self::special_eq`], where `method` gives the method of a class
    /// that the comparison calls, and `None` for a class that compares as
    /// a uniform value.
    pub(super) fn eq_with(
        &self,
        op: CmpOp,
        left: Operand,
        right: Operand,
        site: Site,
        method: &dyn Fn(ClassId) -> Option<(FuncId, bool)>,
    ) -> Result<Expr, Error> {
        let (left_shape, right_shape) = (left.1.clone(), right.1.clone());
        let fixed = [&left, &right]
            .iter()
            .flat_map(|(value, shape)| self.classes_of(value.rep(), || shape.clone()))
            .any(|class| self.is_tuple(class));
        self.dispatch_binary(
            (format!("{op:?}"), left, right, Rep::Bool, site),
            method,
            (method, false),
            // The `__eq__` of a container of the prelude gives
            // `NotImplemented` to an object of a class of the program.
            &|left, right| {
                self.descends(right, left)
                    || (self.copy_file(left).is_some() && self.copy_file(right).is_none())
            },
            // The `__eq__` of `Tuple` takes no tuple of a fixed length, which
            // the `==` of two uniform values takes.
            &|(func, not), object, other, site| {
                if fixed && self.tuple_copy(Rep::Object(self.receiver(func))).is_some() {
                    let uniform = |value| {
                        Box::new(
                            self.coerce(value, Rep::Uniform)
                                .expect("a uniform value holds any value"),
                        )
                    };
                    let eq = Expr::Compare(uniform(object), vec![(CmpOp::Eq, *uniform(other))]);
                    return Ok(if not { Expr::Not(Box::new(eq)) } else { eq });
                }
                Ok(self.call_eq((func, not), object, other, site))
            },
            &|v, w| {
                let eq = self.object_eq(
                    (v, left_shape.clone()),
                    (w, right_shape.clone()),
                    Site::NONE,
                )?;
                Ok(vec![Stmt::Return(Some(match op {
                    CmpOp::Ne => Expr::Not(Box::new(eq)),
                    _ => eq,
                }))])
            },
        )
    }

    /// `left op right` of an arithmetic operator at `node`, where an
    /// operand is an object, as CPython finds it. The reflected method of
    /// the right object, as `__radd__` for `+`, comes first when its class
    /// descends from the class of the left object and has a reflected
    /// method other than the one of the left class. Then comes the method
    /// of the left object, as `__add__`, and then the reflected method of
    /// the right object. The checker proves that one of them has the
    /// method.
    pub(super) fn special_arith(
        &self,
        node: &impl Ranged,
        (op, augmented): (ast::Operator, bool),
        left: Expr,
        right: Expr,
    ) -> Result<Expr, Error> {
        let (name, reflected) =
            arith_methods(op).ok_or_else(|| unsupported(node, "this operator on an object"))?;
        if [left.rep(), right.rep()].iter().any(|rep| {
            !matches!(rep, Rep::Object(_)) && rep.class().is_some() || *rep == Rep::Uniform
        }) {
            return Err(unsupported(node, "an operator on an object of a union"));
        }
        let method = |class, name| self.method_func(class, name).map(|func| (func, false));
        let lefts = self.classes_of(left.rep(), || None);
        let rights = self.classes_of(right.rep(), || None);
        let rets = lefts
            .iter()
            .filter_map(|class| method(*class, name))
            .chain(rights.iter().filter_map(|class| method(*class, reflected)))
            .map(|(func, _)| self.funcs.borrow().get(func).ret)
            .collect::<Vec<_>>();
        if rets.is_empty() {
            return Err(unsupported(node, "this operator on an object"));
        }
        let ret = self
            .join_all(rets)
            .ok_or_else(|| unsupported(node, "methods of an operator with results of two types"))?;
        if !augmented {
            let site = self.site(node.range());
            // Between two builtin values, as two lists, the method of the
            // left one gives the value.
            if let Rep::Object(class) = left.rep()
                && [left.rep(), right.rep()]
                    .iter()
                    .all(|rep| self.is_builtin(*rep))
                && let Some((func, _)) = method(class, name)
            {
                let call = self.call_operator(node, func, left, right, site)?;
                return Ok(self.coerce(call, ret).expect("the join holds every result"));
            }
            // A type variable of the prelude takes no `None`, which is a
            // uniform value with no class.
            let operand = |value: Expr| match value.rep() {
                Rep::None => self
                    .coerce(value, Rep::Uniform)
                    .expect("a uniform value holds None"),
                _ => value,
            };
            let code = Expr::Int(Op::Arith(op).code());
            let args = vec![operand(left), operand(right), code];
            // A uniform operand here is `None`, of no class.
            let hints: Vec<_> = args
                .iter()
                .map(|arg| {
                    (arg.rep() == Rep::Uniform).then(|| TypeArg {
                        rep: Rep::Uniform,
                        classes: Vec::new(),
                    })
                })
                .collect();
            let call =
                self.module_call_hinted("operators", node, "binary_op", (args, &hints), site)?;
            return Ok(self.as_rep(call, ret));
        }
        let message = |class: ClassId| {
            let name = self.classes.borrow().get(class).name().to_owned();
            format!(
                "unsupported operand type(s) for {}: '{name}' and '{name}'",
                operator_symbol(op, augmented)
            )
        };
        // CPython skips the reflected method of an object of the class of
        // the left object, so an object of a class with the reflected
        // method alone raises `TypeError` with an object of its class.
        let same: Vec<_> = lefts
            .into_iter()
            .filter(|class| {
                rights.contains(class)
                    && method(*class, name).is_none()
                    && method(*class, reflected).is_some()
            })
            .collect();
        let reps = [left.rep(), right.rep()];
        let site = self.site(node.range());
        self.dispatch_binary(
            (
                operator_symbol(op, augmented),
                (left, None),
                (right, None),
                ret,
                site,
            ),
            &|class| method(class, name),
            (&|class| method(class, reflected), true),
            &|left, right| {
                self.descends(right, left) && method(right, reflected) != method(left, reflected)
            },
            &|(func, _), object, other, site| {
                let call = self.call_operator(node, func, object, other, site)?;
                Ok(self.coerce(call, ret).expect("the join holds every result"))
            },
            &|_, _| Ok(same_class_error(&same, reps, message)),
        )
    }

    /// Returns `true` if a value of `rep` is a value of a builtin type, as
    /// an `int` or a list, `false` otherwise.
    fn is_builtin(&self, rep: Rep) -> bool {
        match rep {
            Rep::Object(class) => self.copy_file(class).is_some() || self.is_tuple(class),
            Rep::Int | Rep::Float | Rep::Bool | Rep::Str | Rep::None => true,
            _ => false,
        }
    }

    /// `x.method(y)`, with the method of `op` of the class of the object
    /// `x`, or its reflected method when `reflected` holds, as a uniform
    /// value, or `NotImplemented` when the class has no such method. The
    /// intrinsics `special` and `reflected` of the prelude at `node`.
    pub(super) fn special_of(
        &self,
        node: &impl Ranged,
        (op, reflected): (Op, bool),
        x: Expr,
        y: Expr,
    ) -> Result<Expr, Error> {
        let (direct, reflected_name) = op.methods();
        let name = if reflected { reflected_name } else { direct };
        let classes = self.classes_of(x.rep(), || None);
        let with: Vec<(ClassId, FuncId)> = classes
            .iter()
            .filter_map(|class| self.method_func(*class, name).map(|func| (*class, func)))
            .collect();
        let call = |func: FuncId, object, other: Expr, site| {
            // The checker proves that the method takes the operand of the
            // program, which reaches the prelude as a uniform value when
            // its rep has no type variable, as `None`.
            let param = self.funcs.borrow().get(func).params.get(1).copied();
            let other = match param {
                Some(param) if other.rep() == Rep::Uniform && self.holds(Rep::Uniform, param) => {
                    self.as_rep(other, param)
                }
                _ => other,
            };
            let call = self.call_operator(node, func, object, other, site)?;
            Ok::<_, Error>(
                self.coerce(call, Rep::Uniform)
                    .expect("a uniform value holds any value"),
            )
        };
        let site = self.site(node.range());
        match &*with {
            [] => return Ok(Expr::after(x, Expr::after(y, Expr::NotImplemented))),
            [(_, func), ..]
                if matches!(x.rep(), Rep::Object(_))
                    && with.len() == classes.len()
                    && with.iter().all(|(_, other)| other == func) =>
            {
                return call(*func, x, y, site);
            }
            _ => {}
        }
        let reps = [x.rep(), y.rep()];
        let mut body = with
            .iter()
            .map(|(class, func)| {
                try_if_exact(
                    || operand_param(reps, 0),
                    *class,
                    |object| {
                        let value = call(*func, object, operand_param(reps, 1), Site::NONE)?;
                        Ok(vec![Stmt::Return(Some(value))])
                    },
                )
            })
            .collect::<Result<Vec<_>, Error>>()?;
        body.push(Stmt::Return(Some(Expr::NotImplemented)));
        let func = self.operands_func(reps, Rep::Uniform, body);
        Ok(self.operands_call(func, [x, y], Rep::Uniform, site))
    }

    /// Whether the class of `y` descends from the class of `x` and CPython
    /// calls its reflected method of `op` before the method of `x`. An
    /// arithmetic operator asks that the class of `y` has a reflected
    /// method other than the one of the class of `x`, and a comparison
    /// that it has one. The intrinsic `reflected_first` of the prelude.
    pub(super) fn reflected_first(&self, op: Op, x: Expr, y: Expr) -> Expr {
        let (_, reflected) = op.methods();
        let method = |class| self.method_func(class, reflected);
        let lefts = self.classes_of(x.rep(), || None);
        let pairs: Vec<(ClassId, Vec<ClassId>)> = self
            .classes_of(y.rep(), || None)
            .into_iter()
            .filter(|right| method(*right).is_some())
            .map(|right| {
                let ancestors = lefts
                    .iter()
                    .copied()
                    .filter(|left| {
                        *left != right
                            && self.descends(right, *left)
                            && (matches!(op, Op::Compare(_)) || method(right) != method(*left))
                    })
                    .collect();
                (right, ancestors)
            })
            .filter(|(_, ancestors): &(_, Vec<_>)| !ancestors.is_empty())
            .collect();
        self.class_pairs(x, y, pairs)
    }

    /// Whether `x` and `y` are objects of the same class. The intrinsic
    /// `same_class` of the prelude.
    pub(super) fn same_class(&self, x: Expr, y: Expr) -> Expr {
        let rights = self.classes_of(y.rep(), || None);
        let lefts = self.classes_of(x.rep(), || None);
        if let ([left], [right]) = (&*lefts, &*rights)
            && left == right
            && matches!(x.rep(), Rep::Object(_))
            && matches!(y.rep(), Rep::Object(_))
        {
            return Expr::after(x, Expr::after(y, Expr::Bool(true)));
        }
        let pairs = lefts
            .into_iter()
            .filter(|left| rights.contains(left))
            .map(|class| (class, vec![class]))
            .collect();
        self.class_pairs(x, y, pairs)
    }

    /// Whether the class of `y` is one of `pairs` and the class of `x` is
    /// one that the pair gives with it.
    fn class_pairs(&self, x: Expr, y: Expr, pairs: Vec<(ClassId, Vec<ClassId>)>) -> Expr {
        if pairs.is_empty() {
            return Expr::after(x, Expr::after(y, Expr::Bool(false)));
        }
        let reps = [x.rep(), y.rep()];
        let is_exact = |i, class| Expr::IsExact {
            value: Box::new(operand_param(reps, i)),
            class,
        };
        let mut body: Vec<Stmt> = pairs
            .into_iter()
            .map(|(right, lefts)| {
                let left = lefts
                    .into_iter()
                    .map(|left| is_exact(0, left))
                    .reduce(|a, b| Expr::logic(LogicOp::Or, a, b))
                    .expect("a class on the left");
                Stmt::If {
                    cond: Expr::logic(LogicOp::And, is_exact(1, right), left),
                    then: vec![Stmt::Return(Some(Expr::Bool(true)))],
                    else_: Vec::new(),
                }
            })
            .collect();
        body.push(Stmt::Return(Some(Expr::Bool(false))));
        let func = self.operands_func(reps, Rep::Bool, body);
        self.operands_call(func, [x, y], Rep::Bool, Site::NONE)
    }

    /// `left op= right` of an augmented assignment `node`, the value that
    /// goes to the target, a value of the type of the target. An operand of
    /// a union takes each type apart.
    pub(super) fn augmented(
        &self,
        node: &impl Ranged,
        op: ast::Operator,
        (left, left_node): (Expr, &ast::Expr),
        (right, right_node): (Expr, &ast::Expr),
    ) -> Result<Expr, Error> {
        let operands = [(left, left_node), (right, right_node)];
        self.split_operands(left_node, operands, &|[left, right]| {
            self.augmented_on(node, op, (left, left_node), (right, right_node))
        })
    }

    /// [`Self::augmented`] of operands without a union to take apart. An
    /// object on the left whose class has the method of the assignment, as
    /// `__iadd__` for `+=`, calls it, and the other values take the value
    /// of `left op right`.
    fn augmented_on(
        &self,
        node: &impl Ranged,
        op: ast::Operator,
        (left, left_node): (Expr, &ast::Expr),
        (right, right_node): (Expr, &ast::Expr),
    ) -> Result<Expr, Error> {
        let method = |class, name| self.method_func(class, name);
        let name = inplace_method(op);
        let lefts = self.classes_of(left.rep(), || None);
        let inplace = |class| name.and_then(|name| method(class, name));
        if !lefts.iter().any(|class| inplace(*class).is_some()) {
            return self.binary(node, (op, true), (left, left_node), (right, right_node));
        }
        let Rep::Object(class) = left.rep() else {
            return Err(unsupported(node, "an operator on an object of a union"));
        };
        let site = self.site(node.range());
        if let Some(func) = inplace(class)
            && lefts.iter().all(|left| inplace(*left) == Some(func))
        {
            return self.call_operator(node, func, left, right, site);
        }
        let reps = [left.rep(), right.rep()];
        let operand = |i| operand_param(reps, i);
        let mut arms = Vec::new();
        for class in &lefts {
            if let Some(func) = inplace(*class) {
                let exact = Expr::AsExact {
                    value: Box::new(operand(0)),
                    class: *class,
                };
                let call = self.call_operator(node, func, exact, operand(1), Site::NONE)?;
                arms.push((*class, call));
            }
        }
        let rest = if lefts.iter().all(|left| inplace(*left).is_some()) {
            None
        } else {
            Some(self.special_arith(node, (op, true), operand(0), operand(1))?)
        };
        let ret = self
            .join_all(
                arms.iter()
                    .map(|(_, call)| call.rep())
                    .chain(rest.as_ref().map(Expr::rep)),
            )
            .ok_or_else(|| unsupported(node, "methods of an operator with results of two types"))?;
        let coerce = |value| {
            self.coerce(value, ret)
                .expect("the join holds every result")
        };
        let mut body: Vec<Stmt> = arms
            .into_iter()
            .map(|(class, call)| Stmt::If {
                cond: Expr::IsExact {
                    value: Box::new(operand(0)),
                    class,
                },
                then: vec![Stmt::Return(Some(coerce(call)))],
                else_: Vec::new(),
            })
            .collect();
        body.push(match rest {
            Some(value) => Stmt::Return(Some(coerce(value))),
            None => Stmt::Unreachable,
        });
        let func = self.operands_func(reps, ret, body);
        Ok(self.operands_call(func, [left, right], ret, site))
    }

    /// `len(operand)` of `call`, an object, which calls `__len__` of its
    /// class. A negative result raises `ValueError`.
    pub(super) fn special_len(&self, call: &ast::ExprCall, operand: Expr) -> Result<Expr, Error> {
        let len = self.call_special(call, "__len__", vec![operand], &[0])?;
        self.prelude_call(call, "int", "length", vec![len])
    }

    /// The truth of `value`, an object, an object or `None` or a value of
    /// a union, at `node`, as a `bool`, where `shape` gives the type of a
    /// value of a union, and `Err` with `value` back when no class of the
    /// value has `__bool__` or `__len__`. `None` is false.
    pub(super) fn special_truth(
        &self,
        node: &impl Ranged,
        value: Expr,
        shape: impl FnOnce() -> Option<Shape>,
    ) -> Result<Result<Expr, Expr>, Error> {
        let rep = value.rep();
        if rep == Rep::Uniform {
            return self.uniform_truth(node, value, shape());
        }
        let Some(class) = rep.class() else {
            return Ok(Err(value));
        };
        let classes = self.descendants(class);
        if !classes.iter().any(|class| self.has_truth(*class)) {
            return Ok(Err(value));
        }
        let func = self.class_truth(class);
        let site = self.site(node.range());
        if let Rep::Object(_) = rep {
            return Ok(Ok(generated_call(func, vec![value], Rep::Bool, site)));
        }
        let object = Expr::Narrow {
            value: Box::new(param(0, rep)),
            rep: Rep::Object(class),
        };
        let body = vec![
            Stmt::If {
                cond: Expr::IsNone(Box::new(param(0, rep))),
                then: vec![Stmt::Return(Some(Expr::Bool(false)))],
                else_: Vec::new(),
            },
            Stmt::Return(Some(generated_call(func, vec![object], Rep::Bool, site))),
        ];
        let func = self.generated(vec![rep], Rep::Bool, body);
        Ok(Ok(generated_call(func, vec![value], Rep::Bool, site)))
    }

    /// The truth of `value`, a value of a union of `shape`, at `node`, and
    /// `Err` with `value` back when no class of the union has `__bool__`
    /// or `__len__`. An object of a class with one of them calls it, and
    /// the rest of the values take the truth of their type.
    fn uniform_truth(
        &self,
        node: &impl Ranged,
        value: Expr,
        shape: Option<Shape>,
    ) -> Result<Result<Expr, Expr>, Error> {
        let classes = self.uniform_classes(shape, |class| self.has_truth(class));
        if classes.is_empty() {
            return Ok(Err(value));
        }
        let site = self.site(node.range());
        let uniform = || param(0, Rep::Uniform);
        let mut body = Vec::new();
        for class in classes {
            let func = self.exact_truth(class)?;
            body.push(if_exact(uniform, class, |object| {
                let object = widen(object, self.self_rep(func));
                vec![Stmt::Return(Some(generated_call(
                    func,
                    vec![object],
                    Rep::Bool,
                    site,
                )))]
            }));
        }
        body.push(Stmt::Return(Some(Expr::Truth(Box::new(uniform())))));
        let func = self.generated(vec![Rep::Uniform], Rep::Bool, body);
        Ok(Ok(generated_call(func, vec![value], Rep::Bool, site)))
    }

    /// Returns `true` if an object of `class` may be false, `false`
    /// otherwise. An object of a class with `__bool__` or `__len__` may be
    /// false, and so is the empty tuple.
    fn has_truth(&self, class: ClassId) -> bool {
        self.truth_method(class).is_some() || self.is_empty_tuple(class)
    }

    /// The method that gives the truth of an object of `class`, `__bool__`
    /// or else `__len__`, with its name, and `None` when the class has
    /// neither.
    fn truth_method(&self, class: ClassId) -> Option<(&'static str, FuncId)> {
        ["__bool__", "__len__"].into_iter().find_map(|name| {
            let func = self.method_func(class, name)?;
            Some((name, func))
        })
    }

    /// The function that gives the truth of an object of exactly `class`.
    /// It calls `__bool__`, or else `__len__`, which gives `False` for 0
    /// and raises `ValueError` when negative. An object of a class with
    /// neither is true, and the empty tuple is false. Each class whose
    /// truth comes from the same `__len__`, or from neither method in the
    /// same hierarchy, shares the function.
    pub(super) fn exact_truth(&self, class: ClassId) -> Result<FuncId, Error> {
        let method = self.truth_method(class);
        let owner = match method {
            Some(("__bool__", func)) => return Ok(func),
            Some((_, func)) => self.receiver(func),
            None => {
                let classes = self.classes.borrow();
                classes.chain(class).last().expect("a class in its chain")
            }
        };
        if let Some(func) = self.classes.borrow().get(owner).own_truth {
            return Ok(func);
        }
        let object = param(0, Rep::Object(owner));
        let truth = match method {
            Some((_, func)) => {
                let len = generated_call(func, vec![object], Rep::Int, Site::NONE);
                let len = self.prelude_call_at("int", "length", vec![len], Site::NONE)?;
                Expr::Compare(Box::new(len), vec![(CmpOp::Ne, Expr::Int(0))])
            }
            None => Expr::Bool(!self.is_empty_tuple(owner)),
        };
        let func = self.generated(
            vec![Rep::Object(owner)],
            Rep::Bool,
            vec![Stmt::Return(Some(truth))],
        );
        self.classes.borrow_mut().get_mut(owner).own_truth = Some(func);
        Ok(func)
    }

    /// The call at `node` of the method `name` of the class of an object,
    /// with `args` in the order that they run. `params` has the parameter
    /// of each argument, and the object goes to the parameter 0, `self`.
    fn call_special(
        &self,
        node: &impl Ranged,
        name: &str,
        args: Vec<Expr>,
        params: &[usize],
    ) -> Result<Expr, Error> {
        let object = params
            .iter()
            .position(|param| *param == 0)
            .and_then(|at| args.get(at))
            .expect("the object among the arguments");
        let Rep::Object(class) = object.rep() else {
            return Err(unsupported(node, "an operation on an object of a union"));
        };
        let method = self
            .method(class, name)
            .ok_or_else(|| unsupported(node, "this operation on an object"))?;
        let func = self.method_slot(class, method);
        let sig = self.funcs.borrow().get(func).clone();
        let args = args
            .into_iter()
            .zip(params)
            .map(|(arg, param)| {
                let rep = *sig
                    .params
                    .get(*param)
                    .expect("a parameter of each argument");
                self.coerce(arg, rep)
                    .ok_or_else(|| unsupported(node, "an argument of this type"))
            })
            .collect::<Result<Vec<_>, Error>>()?;
        let mut order = vec![0; params.len()];
        for (arg, param) in params.iter().enumerate() {
            *order
                .get_mut(*param)
                .expect("an argument of each parameter") =
                u32::try_from(arg).expect("fewer than 2^32 arguments");
        }
        let in_order = params.iter().enumerate().all(|(arg, param)| arg == *param);
        Ok(Expr::Call {
            func,
            args,
            order: (!in_order).then_some(order),
            rep: sig.ret,
            site: Some(self.site(node.range())),
            check: None,
        })
    }

    /// `x in container` of `c`, where `container` is an object, which calls
    /// `__contains__` of its class. `x` runs first.
    pub(super) fn special_contains(
        &self,
        c: &ast::ExprCompare,
        x: Expr,
        container: Expr,
    ) -> Result<Expr, Error> {
        self.call_special(c, "__contains__", vec![x, container], &[1, 0])
    }

    /// `object[index]` of `sub`, which calls `__getitem__` of the class of
    /// the object.
    pub(super) fn special_getitem(
        &self,
        sub: &ast::ExprSubscript,
        object: Expr,
        index: Expr,
    ) -> Result<Expr, Error> {
        self.call_special(sub, "__getitem__", vec![object, index], &[0, 1])
    }

    /// `object[index] = value` of `target`, which calls `__setitem__` of the
    /// class of the object. The value runs first, then the object and then
    /// the index, as in CPython.
    pub(super) fn special_setitem(
        &self,
        target: &ast::ExprSubscript,
        value: Expr,
        object: Expr,
        index: Expr,
    ) -> Result<Expr, Error> {
        self.call_special(
            target,
            "__setitem__",
            vec![value, object, index],
            &[2, 0, 1],
        )
    }

    /// `-operand` of `u`, an object, which calls `__neg__` of its class.
    pub(super) fn special_neg(&self, u: &ast::ExprUnaryOp, operand: Expr) -> Result<Expr, Error> {
        self.call_special(u, "__neg__", vec![operand], &[0])
    }

    /// The call of `func`, the method of an operator at `node`, with
    /// `object` as `self` and `other` as the other operand.
    fn call_operator(
        &self,
        node: &impl Ranged,
        func: FuncId,
        object: Expr,
        other: Expr,
        site: Site,
    ) -> Result<Expr, Error> {
        let sig = self.funcs.borrow().get(func).clone();
        let (Some(receiver), Some(param)) = (sig.params.first(), sig.params.get(1)) else {
            unreachable!("a method of an operator has self and other");
        };
        // A list takes the count of a repetition as an `int`, which a
        // `bool` gives as 0 or 1.
        let other = match (other.rep(), *param) {
            (Rep::Bool, Rep::Int) if self.list_class(object.rep()).is_some() => {
                Expr::BoolAsInt(Box::new(other))
            }
            _ => other,
        };
        let other = self
            .coerce(other, *param)
            .ok_or_else(|| unsupported(node, "an operator with an operand of this type"))?;
        Ok(generated_call(
            func,
            vec![widen(object, *receiver), other],
            sig.ret,
            site,
        ))
    }

    /// The value of a binary operator on `left` and `right`, a value of
    /// `ret` at `site`, that calls a special method as CPython finds it.
    /// `direct` gives the method that the operator calls on an object of a
    /// class on the left, and `reflected` the one on the right, each with
    /// whether the value is the `not` of the result of the method. The
    /// reflected method of the right object comes first when `first` takes
    /// the class of the left object and its own, two classes that differ.
    /// Then comes the method of the left object, and then
    /// the reflected method of the right object, which `arith` skips when
    /// the two objects have the same class, as CPython does for an
    /// arithmetic operator. `call` calls a method with an object and the
    /// other operand, and `rest` gives the code that runs when no object
    /// has a method, with the two operands. `tag` names the operator, and
    /// the operators of one tag on two objects of the same reps share the
    /// function.
    fn dispatch_binary(
        &self,
        (tag, left, right, ret, site): (String, Operand, Operand, Rep, Site),
        direct: MethodOf,
        (reflected, arith): (MethodOf, bool),
        first: &dyn Fn(ClassId, ClassId) -> bool,
        call: &dyn Fn((FuncId, bool), Expr, Expr, Site) -> Result<Expr, Error>,
        rest: &dyn Fn(Expr, Expr) -> Result<Vec<Stmt>, Error>,
    ) -> Result<Expr, Error> {
        let lefts = self.classes_of(left.0.rep(), || left.1.clone());
        let rights = self.classes_of(right.0.rep(), || right.1.clone());
        // The classes on the left whose objects give the call to the
        // reflected method of an object of each class on the right.
        let firsts: Vec<(ClassId, Vec<ClassId>)> = rights
            .iter()
            .filter(|right| reflected(**right).is_some())
            .map(|right| {
                let ancestors = lefts
                    .iter()
                    .copied()
                    .filter(|left| left != right && first(*left, *right))
                    .collect();
                (*right, ancestors)
            })
            .filter(|(_, ancestors): &(_, Vec<_>)| !ancestors.is_empty())
            .collect();
        // An object of the left class decides when every class that it may
        // be has the same method.
        if firsts.is_empty()
            && let Rep::Object(class) = left.0.rep()
            && let Some(method) = direct(class)
            && lefts.iter().all(|left| direct(*left) == Some(method))
        {
            return call(method, left.0, right.0, site);
        }
        let reps = [left.0.rep(), right.0.rep()];
        // The classes of a uniform operand come from its type, so its
        // function is not shared.
        let key = (!reps.contains(&Rep::Uniform)).then_some((tag, reps, ret));
        let cached = key
            .as_ref()
            .and_then(|key| self.dispatches.borrow().get(key).copied());
        if let Some(func) = cached {
            return Ok(self.operands_call(func, [left.0, right.0], ret, site));
        }
        let operand = |i| operand_param(reps, i);
        let is_exact = |i, class| Expr::IsExact {
            value: Box::new(operand(i)),
            class,
        };
        let exact = |i, class| Expr::AsExact {
            value: Box::new(operand(i)),
            class,
        };
        let mut body = Vec::new();
        let arm = |cond, i, class, method| {
            Ok::<_, Error>(Stmt::If {
                cond,
                then: vec![Stmt::Return(Some(call(
                    method,
                    exact(i, class),
                    operand(1 - i),
                    Site::NONE,
                )?))],
                else_: Vec::new(),
            })
        };
        for (right, ancestors) in firsts {
            let method = reflected(right).expect("a reflected method");
            let left = ancestors
                .into_iter()
                .map(|left| is_exact(0, left))
                .reduce(|a, b| Expr::logic(LogicOp::Or, a, b))
                .expect("an ancestor on the left");
            let cond = Expr::logic(LogicOp::And, is_exact(1, right), left);
            body.push(arm(cond, 1, right, method)?);
        }
        for class in &lefts {
            if let Some(method) = direct(*class) {
                body.push(arm(is_exact(0, *class), 0, *class, method)?);
            }
        }
        // The method of the left object decides when every object that the
        // left operand may be has one.
        let decided =
            matches!(reps[0], Rep::Object(_)) && lefts.iter().all(|left| direct(*left).is_some());
        if !decided {
            for class in &rights {
                if let Some(method) = reflected(*class) {
                    let mut cond = is_exact(1, *class);
                    if arith && lefts.contains(class) {
                        let other = Expr::Not(Box::new(is_exact(0, *class)));
                        cond = Expr::logic(LogicOp::And, cond, other);
                    }
                    body.push(arm(cond, 1, *class, method)?);
                }
            }
        }
        body.extend(rest(operand(0), operand(1))?);
        let func = self.operands_func(reps, ret, body);
        if let Some(key) = key {
            self.dispatches.borrow_mut().insert(key, func);
        }
        Ok(self.operands_call(func, [left.0, right.0], ret, site))
    }

    /// A generated function of two operands of `reps`, with `body`. A
    /// value of `None` has no local of its own, so its parameter is
    /// uniform.
    fn operands_func(&self, reps: [Rep; 2], ret: Rep, body: Vec<Stmt>) -> FuncId {
        let params = reps.map(|rep| if rep == Rep::None { Rep::Uniform } else { rep });
        self.generated(params.to_vec(), ret, body)
    }

    /// The call at `site` of `func`, from [`Self::operands_func`], with
    /// `left` and `right`.
    fn operands_call(&self, func: FuncId, [left, right]: [Expr; 2], ret: Rep, site: Site) -> Expr {
        let arg = |value: Expr| match value.rep() {
            Rep::None => self
                .coerce(value, Rep::Uniform)
                .expect("a uniform value holds None"),
            _ => value,
        };
        generated_call(func, vec![arg(left), arg(right)], ret, site)
    }

    /// The call of `method` of `special_eq` with `object` as `self` and
    /// `other` as the uniform value of the other operand.
    fn call_eq(&self, (func, not): (FuncId, bool), object: Expr, other: Expr, site: Site) -> Expr {
        let receiver = self.self_rep(func);
        let other = self
            .coerce(other, Rep::Uniform)
            .expect("a uniform value holds any value");
        let call = generated_call(func, vec![widen(object, receiver), other], Rep::Bool, site);
        if not { Expr::Not(Box::new(call)) } else { call }
    }

    /// `left == right` of two values that are not objects of a class with
    /// `__eq__`. Two objects are equal when they are the same object, or
    /// objects of the same dataclass with equal fields.
    fn object_eq(&self, left: Operand, right: Operand, site: Site) -> Result<Expr, Error> {
        let theirs = self.dataclasses_in(right.0.rep(), || right.1.clone());
        let mut shared = self.dataclasses_in(left.0.rep(), || left.1.clone());
        shared.retain(|class| theirs.contains(class));
        if !shared.is_empty() {
            return self.dataclass_eq(left.0, right.0, shared, site);
        }
        let rep = self
            .join(left.0.rep(), right.0.rep())
            .expect("list_compare takes a comparison of a list");
        let coerce = |value| self.coerce(value, rep).expect("the join holds both values");
        Ok(Expr::Compare(
            Box::new(coerce(left.0)),
            vec![(CmpOp::Eq, coerce(right.0))],
        ))
    }
}

/// The method that `op` calls on the left object and the reflected one
/// that it calls on the right object, and `None` when `op` is no order.
fn order_methods(op: CmpOp) -> Option<(&'static str, &'static str)> {
    match op {
        CmpOp::Lt => Some(("__lt__", "__gt__")),
        CmpOp::Le => Some(("__le__", "__ge__")),
        CmpOp::Gt => Some(("__gt__", "__lt__")),
        CmpOp::Ge => Some(("__ge__", "__le__")),
        CmpOp::Eq | CmpOp::Ne => None,
    }
}

/// An operator, which a function of the prelude takes as a parameter of the
/// type `Op`. Each copy of the function has one operator, and the
/// parameter holds its code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Op {
    Arith(ast::Operator),
    Compare(CmpOp),
}

/// The arithmetic operators of [`Op`], in the order of their codes.
const ARITH: [ast::Operator; 10] = [
    ast::Operator::Add,
    ast::Operator::Sub,
    ast::Operator::Mult,
    ast::Operator::Div,
    ast::Operator::FloorDiv,
    ast::Operator::Mod,
    ast::Operator::Pow,
    ast::Operator::BitOr,
    ast::Operator::BitAnd,
    ast::Operator::BitXor,
];

/// The comparisons of [`Op`], in the order of their codes after the
/// arithmetic operators.
const COMPARE: [CmpOp; 6] = [
    CmpOp::Eq,
    CmpOp::Ne,
    CmpOp::Lt,
    CmpOp::Le,
    CmpOp::Gt,
    CmpOp::Ge,
];

impl Op {
    /// The method that `self` calls on the left object, and the reflected
    /// one that it calls on the right object.
    fn methods(self) -> (&'static str, &'static str) {
        let methods = match self {
            Op::Arith(op) => arith_methods(op),
            Op::Compare(CmpOp::Eq) => Some(("__eq__", "__eq__")),
            Op::Compare(CmpOp::Ne) => Some(("__ne__", "__ne__")),
            Op::Compare(op) => order_methods(op),
        };
        methods.expect("an operator of the prelude")
    }

    /// The symbol of `self` in the message of its `TypeError`.
    pub(super) fn symbol(self) -> String {
        let symbol = match self {
            Op::Arith(op) => return operator_symbol(op, false),
            Op::Compare(CmpOp::Eq) => "==",
            Op::Compare(CmpOp::Ne) => "!=",
            Op::Compare(CmpOp::Lt) => "<",
            Op::Compare(CmpOp::Le) => "<=",
            Op::Compare(CmpOp::Gt) => ">",
            Op::Compare(CmpOp::Ge) => ">=",
        };
        symbol.to_owned()
    }

    /// The value of a parameter of the type `Op` that holds `self`.
    pub(super) fn code(self) -> i32 {
        let at = match self {
            Op::Arith(op) => ARITH.iter().position(|of| *of == op),
            Op::Compare(op) => COMPARE
                .iter()
                .position(|of| *of == op)
                .map(|at| at + ARITH.len()),
        };
        i32::try_from(at.expect("an operator of the prelude")).expect("a small code")
    }

    /// The operator whose code is `code`, and `None` for no operator.
    pub(super) fn of_code(code: i32) -> Option<Op> {
        let at = usize::try_from(code).ok()?;
        match at.checked_sub(ARITH.len()) {
            None => ARITH.get(at).copied().map(Op::Arith),
            Some(at) => COMPARE.get(at).copied().map(Op::Compare),
        }
    }
}

/// The method that the arithmetic operator `op` calls on the left object
/// and the reflected one that it calls on the right object, and `None`
/// for an operator that the compiler does not call on an object.
fn arith_methods(op: ast::Operator) -> Option<(&'static str, &'static str)> {
    match op {
        ast::Operator::Add => Some(("__add__", "__radd__")),
        ast::Operator::Sub => Some(("__sub__", "__rsub__")),
        ast::Operator::Mult => Some(("__mul__", "__rmul__")),
        ast::Operator::Div => Some(("__truediv__", "__rtruediv__")),
        ast::Operator::FloorDiv => Some(("__floordiv__", "__rfloordiv__")),
        ast::Operator::Mod => Some(("__mod__", "__rmod__")),
        ast::Operator::Pow => Some(("__pow__", "__rpow__")),
        ast::Operator::BitOr => Some(("__or__", "__ror__")),
        ast::Operator::BitAnd => Some(("__and__", "__rand__")),
        ast::Operator::BitXor => Some(("__xor__", "__rxor__")),
        _ => None,
    }
}

/// The method that a binary operator calls on an object of a class, with
/// whether the value is the `not` of the result of the method.
type MethodOf<'f> = &'f dyn Fn(ClassId) -> Option<(FuncId, bool)>;

/// The code that raises the `TypeError` of an arithmetic operator on two
/// objects of the same class among `classes`, the two parameters of
/// `reps` of a generated function, where `message` gives the text for a
/// class.
fn same_class_error(
    classes: &[ClassId],
    reps: [Rep; 2],
    message: impl Fn(ClassId) -> String,
) -> Vec<Stmt> {
    let is_exact = |i: usize, class| Expr::IsExact {
        value: Box::new(operand_param(reps, i)),
        class,
    };
    let mut body: Vec<Stmt> = classes
        .iter()
        .map(|class| Stmt::If {
            cond: Expr::logic(LogicOp::And, is_exact(0, *class), is_exact(1, *class)),
            then: vec![Stmt::Raise {
                class: Class::TypeError,
                arg: Some(Expr::Str(message(*class))),
                site: Site::NONE,
            }],
            else_: Vec::new(),
        })
        .collect();
    body.push(Stmt::Unreachable);
    body
}

/// The symbol of the operator `op` in the message of its `TypeError`, of
/// the augmented assignment when `augmented` is true.
fn operator_symbol(op: ast::Operator, augmented: bool) -> String {
    let symbol = match op {
        ast::Operator::Pow if !augmented => return "** or pow()".to_owned(),
        ast::Operator::Add => "+",
        ast::Operator::Sub => "-",
        ast::Operator::Mult => "*",
        ast::Operator::Div => "/",
        ast::Operator::FloorDiv => "//",
        ast::Operator::Mod => "%",
        ast::Operator::Pow => "**",
        ast::Operator::BitOr => "|",
        ast::Operator::BitAnd => "&",
        ast::Operator::BitXor => "^",
        _ => unreachable!("an operator with a special method"),
    };
    if augmented {
        format!("{symbol}=")
    } else {
        symbol.to_owned()
    }
}

/// The method of the augmented assignment of `op`, as `__iadd__` for `+=`,
/// and `None` for an operator that the compiler does not call on an
/// object.
fn inplace_method(op: ast::Operator) -> Option<&'static str> {
    match op {
        ast::Operator::Add => Some("__iadd__"),
        ast::Operator::Sub => Some("__isub__"),
        ast::Operator::Mult => Some("__imul__"),
        ast::Operator::Div => Some("__itruediv__"),
        ast::Operator::FloorDiv => Some("__ifloordiv__"),
        ast::Operator::Mod => Some("__imod__"),
        ast::Operator::Pow => Some("__ipow__"),
        ast::Operator::BitOr => Some("__ior__"),
        ast::Operator::BitAnd => Some("__iand__"),
        ast::Operator::BitXor => Some("__ixor__"),
        _ => None,
    }
}

/// The parameter `i`, 0 or 1, of a function of two operands of `reps`,
/// from [`Lowering::operands_func`]. An operand of `None` is the `None`
/// itself.
fn operand_param(reps: [Rep; 2], i: usize) -> Expr {
    match if i == 0 { reps[0] } else { reps[1] } {
        Rep::None => Expr::None,
        rep => param(i, rep),
    }
}

#[cfg(test)]
mod tests {
    use ruff_python_ast as ast;

    use super::{ARITH, COMPARE, Op, arith_methods, inplace_method, order_methods};
    use crate::ir::CmpOp;
    use crate::lower::class::COMPILED_SPECIAL;

    /// A class may define each method that an operator calls, so the list
    /// of the class has every name of the tables of the operators.
    #[test]
    fn each_operator_has_its_code() {
        let ops = ARITH
            .iter()
            .map(|op| Op::Arith(*op))
            .chain(COMPARE.iter().map(|op| Op::Compare(*op)));
        for op in ops {
            assert_eq!(Op::of_code(op.code()), Some(op));
        }
        assert_eq!(Op::of_code(-1), None);
        assert_eq!(Op::of_code(16), None);
    }

    #[test]
    fn compiled_special_has_each_method_of_an_operator() {
        let operators = [
            ast::Operator::Add,
            ast::Operator::Sub,
            ast::Operator::Mult,
            ast::Operator::MatMult,
            ast::Operator::Div,
            ast::Operator::Mod,
            ast::Operator::Pow,
            ast::Operator::LShift,
            ast::Operator::RShift,
            ast::Operator::BitOr,
            ast::Operator::BitXor,
            ast::Operator::BitAnd,
            ast::Operator::FloorDiv,
        ];
        let orders = [
            CmpOp::Eq,
            CmpOp::Ne,
            CmpOp::Lt,
            CmpOp::Le,
            CmpOp::Gt,
            CmpOp::Ge,
        ];
        let names = operators
            .into_iter()
            .filter_map(arith_methods)
            .chain(orders.into_iter().filter_map(order_methods))
            .flat_map(|(name, reflected)| [name, reflected])
            .chain(operators.into_iter().filter_map(inplace_method));
        for name in names {
            assert!(COMPILED_SPECIAL.contains(&name), "{name}");
        }
    }
}
