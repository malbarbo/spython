//! The comparisons of the objects of a class: `==` and the order that the decorator
//! of a dataclass writes.

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};

use crate::Error;
use crate::ir::{ClassId, CmpOp, Expr, FieldId, FuncId, LogicOp, Rep, Site, Stmt};
use crate::lower::Lowering;
use crate::lower::build::{generated_call, if_exact, own, param, switch};
use crate::lower::operators::COMPARE;
use crate::lower::shapes::{Shape, expr_shape};
use crate::lower::special::order_methods;

impl Lowering<'_, '_> {
    /// Returns `true` if the lowered operands `left` and `right`, each with
    /// its node, may be objects of the same dataclass, `false` otherwise.
    pub(in crate::lower) fn share_dataclass(
        &self,
        left: &(Expr, &ast::Expr),
        right: &(Expr, &ast::Expr),
    ) -> bool {
        let right = self.dataclasses_of(right);
        self.dataclasses_of(left)
            .iter()
            .any(|class| right.contains(class))
    }

    /// The dataclasses whose objects the lowered `operand`, with its node,
    /// may be.
    fn dataclasses_of(&self, (lowered, node): &(Expr, &ast::Expr)) -> Vec<ClassId> {
        self.dataclasses_in(lowered.rep(), || expr_shape(self.model(), *node))
    }

    /// The dataclasses with an `__eq__` of the decorator whose objects a
    /// value of `rep` may be, where `shape` gives the type of a uniform
    /// value.
    pub(in crate::lower) fn dataclasses_in(
        &self,
        rep: Rep,
        shape: impl FnOnce() -> Option<Shape>,
    ) -> Vec<ClassId> {
        if !self.classes.borrow().eq_dataclasses {
            return Vec::new();
        }
        match rep {
            Rep::Object(class) | Rep::ObjectOrNone(class) => {
                let mut classes = self.classes.borrow().descendants(class);
                classes.retain(|class| self.eq_owner(*class).is_some());
                classes
            }
            Rep::Uniform => self.uniform_dataclasses(shape()),
            _ => Vec::new(),
        }
    }

    /// The dataclass whose `__eq__` an object of exactly `class` takes,
    /// the first class of its chain whose decorator writes one, and `None`
    /// when the object compares by its identity.
    pub(in crate::lower) fn eq_owner(&self, class: ClassId) -> Option<ClassId> {
        self.writer(class, "__eq__")
    }

    /// The dataclass of the chain of `class` whose decorator writes the
    /// method `name`, before any body that defines it, and `None` without
    /// one.
    pub(in crate::lower) fn writer(&self, class: ClassId, name: &str) -> Option<ClassId> {
        match self.classes.borrow().nearest(class, name) {
            Some((class, None)) => Some(class),
            _ => None,
        }
    }

    /// The method `name` of an order of an object of exactly `class`, as
    /// the decorator of a dataclass writes it, and `None` when the object
    /// has no such method. A later round writes its code.
    pub(in crate::lower) fn order_method(&self, class: ClassId, name: &str) -> Option<FuncId> {
        let op = COMPARE
            .into_iter()
            .find(|op| order_methods(*op).is_some_and(|(method, _)| method == name))?;
        self.writer(class, name)?;
        if let Some(&func) = self.classes.borrow().get(class).funcs.orders.get(&op) {
            return Some(func);
        }
        let func = self.reserve(vec![Rep::Object(class), Rep::Uniform], Rep::Uniform);
        (self.classes.borrow_mut().get_mut(class).funcs.orders).insert(op, func);
        // The code reads nothing that changes with the classes.
        self.define_later(
            func,
            true,
            |_| (),
            move |this, ()| this.order_body(class, op),
        );
        Some(func)
    }

    /// The code of the method of the order `op` of an object of exactly
    /// `class`, as CPython 3.13 writes it. An object of the same class
    /// compares as a tuple of the fields of the class of
    /// [`Self::writer`] of the method, and any other value gives
    /// `NotImplemented`.
    fn order_body(&self, class: ClassId, op: CmpOp) -> Result<Vec<Stmt>, Error> {
        let name = order_methods(op).expect("an order").0;
        let owner = self.writer(class, name).expect("a class with an order");
        let def = self.classes.borrow().get(owner).def();
        // A subclass puts its own fields after the fields of the owner.
        let fields = self.fields_where(owner, |options| options.compare);
        // The checker rejects an order of tuples whose items may be `None`,
        // so a field that may be `None` goes in the tuple as a uniform value.
        let item_rep = |rep| match rep {
            Rep::StrOrNone | Rep::ObjectOrNone(_) => Rep::Uniform,
            rep => rep,
        };
        let reps = self.field_reps(class);
        let reps = (fields.iter())
            .map(|i| item_rep(*reps.get(i.index()).expect("a field of the owner")))
            .collect();
        let tuple = self.tuple_class(reps);
        let other = || param(1, Rep::Uniform);
        let theirs = || Expr::AsExact {
            value: Box::new(other()),
            class,
        };
        let items = |object: &dyn Fn() -> Expr| {
            (fields.iter())
                .map(|i| {
                    let value = self.field_at(object(), class, *i);
                    let rep = item_rep(value.rep());
                    self.coerce(value, rep)
                        .expect("a uniform value holds any value")
                })
                .collect()
        };
        let (ours, theirs) = (items(&|| own(class)), items(&theirs));
        let order = self.tuple_order(def, tuple, tuple, op)?;
        let test = generated_call(
            order,
            vec![self.new_tuple(tuple, ours), self.new_tuple(tuple, theirs)],
            Rep::Bool,
            self.dataclass_site(owner, name, 0),
        );
        Ok(vec![
            Stmt::If {
                cond: Expr::IsExact {
                    value: Box::new(other()),
                    class,
                },
                then: vec![Stmt::Return(Some(self.uniform(test)))],
                else_: Vec::new(),
            },
            Stmt::Return(Some(Expr::NotImplemented)),
        ])
    }

    /// The dataclasses with an `__eq__` of the decorator that a uniform
    /// value of `shape` may be, in the order of their ids.
    pub(in crate::lower) fn uniform_dataclasses(&self, shape: Option<Shape>) -> Vec<ClassId> {
        self.uniform_classes(shape, |class| self.eq_owner(class).is_some())
    }

    /// Declares the `__eq__` of each copy of a generic class of the prelude
    /// whose objects the program makes, which two uniform values of the
    /// copy call. Returns `true` if it declares a function, `false` otherwise.
    pub(in crate::lower) fn declare_copy_eqs(&self) -> bool {
        let mut declared = false;
        for class in self.all_classes() {
            let waits = {
                let classes = self.classes.borrow();
                classes.get(class).copy.is_some()
                    && classes.instantiated.contains(&class)
                    && classes
                        .own_method(class, "__eq__")
                        .is_some_and(|method| method.func.is_none())
            };
            if waits {
                self.method(class, "__eq__");
                declared = true;
            }
        }
        declared
    }

    /// The comparison `c`, with `ops` and the lowered `operands`, where two
    /// operands may be objects of the same dataclass. The `__eq__` of the
    /// class compares them.
    pub(in crate::lower) fn dataclass_compare(
        &self,
        c: &ast::ExprCompare,
        ops: Vec<CmpOp>,
        operands: Vec<(Expr, &ast::Expr)>,
    ) -> Result<Expr, Error> {
        let what = (
            "a chain of comparisons of dataclasses",
            "an order of objects",
        );
        self.equality(c, (ops, operands), what, |left, right| {
            let theirs = self.dataclasses_of(&right);
            let mut shared = self.dataclasses_of(&left);
            shared.retain(|class| theirs.contains(class));
            self.dataclass_eq(left.0, right.0, shared, self.site(c.range()))
        })
    }

    /// `left == right` at `site`, where both may be objects of the
    /// dataclasses `classes`. The `__eq__` of a class compares two objects
    /// of the class.
    pub(in crate::lower) fn dataclass_eq(
        &self,
        left: Expr,
        right: Expr,
        classes: Vec<ClassId>,
        site: Site,
    ) -> Result<Expr, Error> {
        if let (Some(a), Some(b)) = (left.rep().class(), right.rep().class())
            && a == b
        {
            let object = Rep::Object(a);
            let (func, operands) = if left.rep() == object && right.rep() == object {
                (self.objects_eq(a)?, vec![left, right])
            } else {
                let rep = Rep::ObjectOrNone(a);
                let coerced = |value| self.coerce(value, rep).expect("an object or None");
                (self.eq_or_none(a)?, vec![coerced(left), coerced(right)])
            };
            return Ok(generated_call(func, operands, Rep::Bool, site));
        }
        let eqs = classes
            .into_iter()
            .map(|class| Ok((class, self.objects_eq(class)?)))
            .collect::<Result<_, Error>>()?;
        let uniform = |value| Box::new(self.uniform(value));
        Ok(Expr::UniformEq {
            left: uniform(left),
            right: uniform(right),
            eqs,
            site,
        })
    }

    /// The function `__eq__` of an object of exactly `class`, a dataclass,
    /// as CPython 3.13 writes it. Two objects are equal when they are the
    /// same object, or when each field of the class of [`Self::eq_owner`]
    /// is equal in both, in order. Without that class, two objects are
    /// equal when they are the same object.
    fn class_eq(&self, class: ClassId) -> Result<FuncId, Error> {
        if let Some(func) = self.classes.borrow().get(class).funcs.eq {
            return Ok(func);
        }
        let object = Rep::Object(class);
        let func = self.reserve(vec![object, object], Rep::Bool);
        // A field may hold an object of the class itself.
        self.classes.borrow_mut().get_mut(class).funcs.eq = Some(func);
        let other = || param(1, object);
        let same = Expr::Is(Box::new(own(class)), Box::new(other()));
        let Some(owner) = self.eq_owner(class) else {
            self.define(func, false, vec![Stmt::Return(Some(same))]);
            return Ok(func);
        };
        let site = self.dataclass_site(owner, "__eq__", 0);
        let compared: Vec<(FieldId, Shape)> = {
            let fields = self.fields_where(owner, |options| options.compare);
            let classes = self.classes.borrow();
            let declared = classes.get(owner);
            (fields.into_iter())
                .map(|i| (i, declared.field(i).shape.clone()))
                .map(|(i, shape)| (i, shape.expect("a field of the program")))
                .collect()
        };
        let equal = compared
            .into_iter()
            .map(|(i, shape)| {
                let theirs = self.field_at(other(), class, i);
                self.field_eq(self.own_field(class, i), theirs, site, shape)
            })
            .collect::<Result<Vec<_>, Error>>();
        let equal = (self.or_abandon(func, equal, || {
            self.classes.borrow_mut().get_mut(class).funcs.eq = None;
        })?)
        .into_iter()
        .reduce(|before, eq| Expr::logic(LogicOp::And, before, eq));
        let body = Expr::logic(LogicOp::Or, same, equal.unwrap_or(Expr::Bool(true)));
        self.define(func, true, vec![Stmt::Return(Some(body))]);
        Ok(func)
    }

    /// Whether `ours` and `theirs`, the values of a field of two objects
    /// of a dataclass, are equal, as a `bool`. The field has the type
    /// `shape`, and the code at `site` compares the values.
    fn field_eq(&self, ours: Expr, theirs: Expr, site: Site, shape: Shape) -> Result<Expr, Error> {
        let rep = ours.rep();
        if self.calls_eq(
            (rep, || Some(shape.clone())),
            (rep, || Some(shape.clone())),
            CmpOp::Eq,
        ) {
            return self.special_eq(
                &TextRange::default(),
                CmpOp::Eq,
                (ours, Some(shape.clone())),
                (theirs, Some(shape)),
                site,
            );
        }
        let classes = self.uniform_dataclasses(Some(shape));
        if !classes.is_empty() {
            return self.dataclass_eq(ours, theirs, classes, site);
        }
        // A union compares by the types of its values.
        if matches!(rep, Rep::StrOrNone | Rep::Uniform) {
            return Ok(Expr::compare(
                self.uniform(ours),
                CmpOp::Eq,
                self.uniform(theirs),
            ));
        }
        Ok(Expr::compare(ours, CmpOp::Eq, theirs))
    }

    /// The function that compares two objects of `class`, a dataclass, or
    /// of a subclass. The `__eq__` of the class of an object compares it
    /// with another object of the same class. Objects of two classes are
    /// equal when they are the same object, since the `__eq__` of each gives
    /// `NotImplemented`. The function of a class with subclasses has no
    /// frame.
    fn objects_eq(&self, class: ClassId) -> Result<FuncId, Error> {
        let classes = self.descendants(class);
        if let [only] = *classes {
            return self.class_eq(only);
        }
        if let Some(func) = self.classes.borrow().get(class).funcs.objects_eq {
            return Ok(func);
        }
        let arms = (classes.into_iter())
            .map(|exact| Ok((exact, (exact, self.class_eq(exact)?))))
            .collect::<Result<Vec<_>, Error>>()?;
        let object = Rep::Object(class);
        let param = |i| param(i, object);
        let switch = switch(
            || param(0),
            arms,
            |(exact, eq), a| {
                vec![if_exact(
                    || param(1),
                    exact,
                    |b| {
                        vec![Stmt::Return(Some(generated_call(
                            eq,
                            vec![a, b],
                            Rep::Bool,
                            Site::Caller,
                        )))]
                    },
                )]
            },
        );
        let same = Expr::Is(Box::new(param(0)), Box::new(param(1)));
        let body = vec![switch, Stmt::Return(Some(same))];
        let func = self.generated(vec![object, object], Rep::Bool, body);
        self.classes.borrow_mut().get_mut(class).funcs.objects_eq = Some(func);
        Ok(func)
    }

    /// The function that compares two values of `class`, a dataclass, that
    /// may be `None`. A value is equal to `None` when it is `None`, and
    /// [`Self::objects_eq`] compares two objects. The function has no frame.
    fn eq_or_none(&self, class: ClassId) -> Result<FuncId, Error> {
        if let Some(func) = self.classes.borrow().get(class).funcs.eq_or_none {
            return Ok(func);
        }
        let or_none = Rep::ObjectOrNone(class);
        let param = |i| param(i, or_none);
        let is_none = |i| Expr::IsNone(Box::new(param(i)));
        let object = |i| Expr::Narrow {
            value: Box::new(param(i)),
            rep: Rep::Object(class),
        };
        let body = Expr::IfElse {
            cond: Box::new(Expr::logic(LogicOp::Or, is_none(0), is_none(1))),
            then: Box::new(Expr::Is(Box::new(param(0)), Box::new(param(1)))),
            else_: Box::new(generated_call(
                self.objects_eq(class)?,
                vec![object(0), object(1)],
                Rep::Bool,
                Site::Caller,
            )),
        };
        let body = vec![Stmt::Return(Some(body))];
        let func = self.generated(vec![or_none, or_none], Rep::Bool, body);
        self.classes.borrow_mut().get_mut(class).funcs.eq_or_none = Some(func);
        Ok(func)
    }
}
