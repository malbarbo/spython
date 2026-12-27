//! The displays and the constructor of `list`, and the items of a display, which a
//! `tuple` and a `set` build too.

use ruff_python_ast as ast;
use ruff_text_size::Ranged;

use super::build::{generated_call, read};
use super::operators::{Op, Side};
use super::prelude_class::PreludeClass;
use super::shapes::{Shape, expr_shape};
use super::{Lowering, unsupported};
use crate::Error;
use crate::cpython::Class;
use crate::ir::{ClassId, Expr, Place, Rep, Site, Stmt};

/// The call that puts the value of `node`, an item of a display, in the
/// list or the `set` that a variable holds.
type PutItem<'f> = dyn Fn((Place, Rep), &ast::Expr) -> Result<Expr, Error> + 'f;

/// What puts the items of `value`, the value of `node`, a starred item of
/// a display, in the list or the `set` that a variable holds, at the end
/// of `stmts`.
type Spread<'f> =
    dyn Fn(&mut Vec<Stmt>, (Place, Rep), (&ast::Expr, Expr)) -> Result<(), Error> + 'f;

impl Lowering<'_, '_> {
    /// The list of the literal `list`, whose type the checker gives, as the
    /// annotation of `xs: list[int] = [True]` does. A literal that fits more
    /// than one list of a union, as `[True]` for `list[int] | list[bool]`,
    /// takes the first one.
    pub(super) fn list(&self, expr: &ast::Expr, list: &ast::ExprList) -> Result<Expr, Error> {
        let class = match expr_shape(self.model(), expr) {
            Some(Shape::Union(types)) => types.into_iter().find_map(|shape| {
                self.rep_of(Some(shape))
                    .and_then(|rep| self.list_class(rep))
            }),
            shape => self.rep_of(shape).and_then(|rep| self.list_class(rep)),
        };
        let Some(class) = class else {
            return Err(self.unsupported_type(list, "a list of this type"));
        };
        let site = self.site(expr.range());
        self.list_of_items(class, &list.elts, site)
    }

    /// A new list of the copy `class` of `List`, with an item for each of
    /// `elts` and the items of each starred one, which run in order. As
    /// `BUILD_LIST` does, the items before the first starred one make the
    /// list, and then each starred one extends it and each other one goes
    /// at the end. A list of `class` puts its array in at once, as
    /// `LIST_EXTEND` does, and a tuple of a fixed length puts its fields.
    pub(super) fn list_of_items(
        &self,
        class: ClassId,
        elts: &[ast::Expr],
        site: Site,
    ) -> Result<Expr, Error> {
        let item = self.list_item_of(Rep::Object(class)).expect("a list");
        let (before, after) = elts.split_at(first_starred(elts));
        let items = before
            .iter()
            .map(|elt| self.literal_item(elt, item))
            .collect::<Result<_, _>>()?;
        let list = self.list_from(class, items, site);
        if after.is_empty() {
            return Ok(list);
        }
        let append = self.method_func(class, "append").expect("List has append");
        let put_item = |list, elt: &ast::Expr| {
            let value = self.literal_item(elt, item)?;
            Ok(self.call_own(append, read(list), vec![value], site))
        };
        let spread = |stmts: &mut Vec<Stmt>, list, (node, value): (&ast::Expr, Expr)| {
            self.put_items(stmts, list, (node, value), (self.site(node.range()), site))
        };
        self.put_rest(list, after, &put_item, &spread)
    }

    /// Puts the items of `value`, the value of `node`, at the end of `list`
    /// by code at the end of `stmts`. A list puts its array in at once, and
    /// a tuple of a fixed length puts its fields. An exception of the
    /// `__iter__` of `value` has the site `iter_site`, and one of its items
    /// has `site`.
    fn put_items(
        &self,
        stmts: &mut Vec<Stmt>,
        list: (Place, Rep),
        (node, value): (&ast::Expr, Expr),
        (iter_site, site): (Site, Site),
    ) -> Result<(), Error> {
        let class = list.1.class().expect("a list");
        let item = self.list_item_of(list.1).expect("a list");
        let put = |name, value| {
            let method = self.method_func(class, name).expect("a method of List");
            Stmt::Expr(self.call_own(method, read(list), vec![value], site))
        };
        if value.rep() == list.1 {
            stmts.push(put("extend", value));
        } else if let Some(tuple) = self.tuple_object(value.rep()) {
            let held = self.hold(stmts, value);
            for i in 0..self.field_count(tuple) {
                let field = self.field_at(read(held), tuple, i);
                let field = self
                    .coerce_item(field, item)
                    .ok_or_else(|| unsupported(node, "an item of this type"))?;
                stmts.push(put("append", field));
            }
        } else {
            let it = self.iter_hinted(node, value, iter_site)?;
            stmts.push(put("extend_iter", it));
        }
        Ok(())
    }

    /// [`Self::put_items`] for `extend` and `+=` at `site`, where `value`
    /// may be `list` itself. The items of a list go in at once, so an
    /// `Iterable` that holds a list takes a test.
    fn extend_list(
        &self,
        stmts: &mut Vec<Stmt>,
        list: (Place, Rep),
        (node, value): (&ast::Expr, Expr),
        site: Site,
    ) -> Result<(), Error> {
        if value.rep() != Rep::Uniform {
            return self.put_items(stmts, list, (node, value), (site, site));
        }
        let held = self.hold(stmts, value);
        let (mut then, mut else_) = (Vec::new(), Vec::new());
        let other = Expr::Narrow {
            value: Box::new(read(held)),
            rep: list.1,
        };
        self.put_items(&mut then, list, (node, other), (site, site))?;
        self.put_items(&mut else_, list, (node, read(held)), (site, site))?;
        stmts.push(Stmt::If {
            cond: Expr::IsInstance {
                value: Box::new(read(held)),
                rep: Some(list.1),
                check: None,
            },
            then,
            else_,
        });
        Ok(())
    }

    /// `xs.extend(arg)` of `call`, where `receiver` is the list, the value
    /// of `node`. An argument of a union takes each type apart.
    pub(super) fn list_extend(
        &self,
        call: &ast::ExprCall,
        (node, receiver): (&ast::Expr, Expr),
        args: &[ast::Expr],
    ) -> Result<Expr, Error> {
        let ([arg], []) = (args, &*call.arguments.keywords) else {
            return Err(unsupported(
                call,
                "a call of this method with these arguments",
            ));
        };
        let receiver = match &*call.func {
            ast::Expr::Attribute(attr) => {
                let text = "'NoneType' object has no attribute 'extend'";
                self.not_none(receiver, text.to_owned(), attr)
            }
            _ => receiver,
        };
        let value = self.items_expr(arg)?;
        self.split_operands(call, [(receiver, node), (value, arg)], &|[list, value]| {
            let mut stmts = Vec::new();
            let list = self.hold(&mut stmts, list);
            self.extend_list(&mut stmts, list, (arg, value), self.site(call.range()))?;
            Ok(Expr::block(stmts, Expr::None))
        })
    }

    /// `left += right` at `node`, where `left` is a list and `right` is not.
    /// As in `PyNumber_InPlaceAdd`, the `__radd__` of an object comes first,
    /// and the list takes the items when it gives `NotImplemented`.
    pub(super) fn list_iadd(
        &self,
        node: &impl Ranged,
        (left, left_node): (Expr, &ast::Expr),
        (right, right_node): (Expr, &ast::Expr),
    ) -> Result<Expr, Error> {
        let right = self.items_only(right);
        let site = self.site(node.range());
        let mut stmts = Vec::new();
        let list = self.hold(&mut stmts, left);
        // An `Iterable` may hold an object of any class with `__iter__`.
        let classes = match right.rep() {
            Rep::Object(class) => self.descendants(class),
            Rep::Uniform => (self.all_classes())
                .filter(|class| self.program_method(*class, "__iter__").is_some())
                .collect(),
            _ => Vec::new(),
        };
        let reflected = |class: &ClassId| self.program_method(*class, "__radd__").is_some();
        if !classes.iter().any(reflected) {
            self.iadd_items(&mut stmts, list, (right_node, right), site)?;
            return Ok(Expr::block(stmts, read(list)));
        }
        // The checker looks at the `__iadd__` of the list alone, and the
        // `__radd__` may take or give a value of another type. The target
        // takes any value when it is a protocol.
        let protocol = self.protocol_of(left_node).is_some();
        let shape = expr_shape(self.model(), left_node);
        let (fit, unfit): (Vec<_>, Vec<_>) = (classes.into_iter()).partition(|class| {
            protocol || !reflected(class) || self.radd_fits(*class, shape.as_ref())
        });
        let text = "+= of a list and an object whose __radd__ has another type";
        if let Rep::Object(class) = right.rep()
            && unfit.contains(&class)
        {
            return Err(unsupported(node, text));
        }
        let right = self.hold(&mut stmts, right);
        for class in &unfit {
            stmts.push(Stmt::If {
                cond: Expr::IsExact {
                    value: Box::new(read(right)),
                    class: *class,
                },
                then: vec![self.raise_stmt(Class::Limit, Some(Expr::Str(text.to_owned())), site)],
                else_: Vec::new(),
            });
        }
        let mut extend = Vec::new();
        self.iadd_items(&mut extend, list, (right_node, read(right)), site)?;
        if !fit.iter().any(reflected) {
            stmts.extend(extend);
            return Ok(Expr::block(stmts, read(list)));
        }
        // The call tests the class of a uniform value.
        let object = match &*unfit {
            [] => read(right),
            _ => self.uniform(read(right)),
        };
        let value = match protocol {
            true => self.uniform(read(list)),
            false => read(list),
        };
        let target = self.hold(&mut stmts, value);
        let lists = self.descendants(list.1.class().expect("a list"));
        let added = self.special_of(
            node,
            (Op::Arith(ast::Operator::Add), Side::Reflected),
            (object, fit),
            (read(target), lists),
        )?;
        let added = self.hold(&mut stmts, added);
        stmts.push(Stmt::If {
            cond: Expr::Is(Box::new(read(added)), Box::new(Expr::NotImplemented)),
            then: extend,
            else_: vec![Stmt::Assign {
                targets: vec![target.0],
                value: self.as_rep(read(added), target.1),
            }],
        });
        Ok(Expr::block(stmts, read(target)))
    }

    /// [`Self::extend_list`] for `+=`, whose `value` may be an object without
    /// `__iter__` when the list is a value of a protocol.
    fn iadd_items(
        &self,
        stmts: &mut Vec<Stmt>,
        list: (Place, Rep),
        (node, value): (&ast::Expr, Expr),
        site: Site,
    ) -> Result<(), Error> {
        let has = |class, name| self.program_method(class, name).is_some();
        let Rep::Object(class) = value.rep() else {
            return self.extend_list(stmts, list, (node, value), site);
        };
        if self.copy_file(class).is_some() || self.is_tuple(class) || has(class, "__iter__") {
            return self.extend_list(stmts, list, (node, value), site);
        }
        let mut classes = self.descendants(class).into_iter();
        let (error, text) = if classes
            .any(|class| has(class, "__iter__") || has(class, "__getitem__"))
        {
            let text = "+= of a list and an object of a type without __iter__";
            stmts.push(Stmt::Expr(value));
            (Class::Limit, Expr::Str(text.to_owned()))
        } else {
            let args = vec![self.uniform(value)];
            let text = self.module_call_at("operators", node, "not_iterable", args, Site::Never)?;
            (Class::TypeError, text)
        };
        stmts.push(self.raise_stmt(error, Some(text), site));
        Ok(())
    }

    /// Returns `true` if the `__radd__` of `class` takes a list of the type
    /// `list` and gives one, `false` otherwise.
    fn radd_fits(&self, class: ClassId, list: Option<&Shape>) -> bool {
        let Some((params, ret)) = self.method_shapes(class, "__radd__") else {
            return false;
        };
        let is_object =
            |shape: &Shape| matches!(shape, Shape::Instance(class, _) if self.is_object(class));
        Some(&ret) == list
            && (params.get(1)).is_some_and(|param| Some(param) == list || is_object(param))
    }

    /// `built`, a list or a `set`, with the items of `elts` after it. Each
    /// item runs in order, and then `put_item` puts in an item that is not
    /// starred, and `spread` puts in the items of the value of a starred
    /// one. A starred empty tuple puts no item, and it has no type of item
    /// to iterate with.
    pub(super) fn put_rest(
        &self,
        built: Expr,
        elts: &[ast::Expr],
        put_item: &PutItem,
        spread: &Spread,
    ) -> Result<Expr, Error> {
        let mut stmts = Vec::new();
        let built = self.hold(&mut stmts, built);
        for elt in elts {
            let ast::Expr::Starred(starred) = elt else {
                stmts.push(Stmt::Expr(put_item(built, elt)?));
                continue;
            };
            let value = self.items_expr(&starred.value)?;
            if self.is_empty_tuple_value(&value) {
                stmts.push(Stmt::Expr(value));
                continue;
            }
            spread(&mut stmts, built, (&starred.value, value))?;
        }
        Ok(Expr::block(stmts, read(built)))
    }

    /// Returns `true` if `value` is an empty tuple, `false` otherwise. A
    /// starred empty tuple puts no item in a display, and it has no type of
    /// item to iterate with.
    fn is_empty_tuple_value(&self, value: &Expr) -> bool {
        self.tuple_object(value.rep())
            .is_some_and(|class| self.is_empty_tuple(class))
    }

    /// A new list of the copy `class` of `List` with `items`, which have
    /// the rep of its items. The method `done` takes the array of the
    /// items.
    pub(super) fn list_from(&self, class: ClassId, items: Vec<Expr>, site: Site) -> Expr {
        let done = self.method_func(class, "done").expect("List has done");
        let params = self.funcs.borrow().get(done).params.clone();
        let [_, Rep::Array(array)] = params[..] else {
            unreachable!("done takes an array");
        };
        let args = vec![
            self.new_copy(class, Vec::new(), site),
            Expr::Array { array, items },
        ];
        generated_call(done, args, Rep::Object(class), site)
    }

    /// `node`, an item of a literal, as a value of `rep`, the rep of the
    /// items. A `bool` among `int`s is the `int` it is.
    pub(super) fn literal_item(&self, node: &ast::Expr, rep: Rep) -> Result<Expr, Error> {
        if node.is_starred_expr() {
            return Err(unsupported(node, "a starred item"));
        }
        self.coerce_item(self.expr(node)?, rep)
            .ok_or_else(|| self.unsupported_type(node, "an item of this type"))
    }

    /// `value` as an item of `rep`, as [`Self::coerce`] gives it, where a
    /// `bool` becomes an item of `int` too.
    pub(super) fn coerce_item(&self, value: Expr, rep: Rep) -> Option<Expr> {
        let value = match (value.rep(), rep) {
            (Rep::Bool, Rep::Int) => Expr::BoolAsInt(Box::new(value)),
            _ => value,
        };
        self.coerce(value, rep)
    }

    /// `value`, or the read of a local that `stmts` gives it, so that it
    /// runs where `stmts` runs. A constant has nothing to run.
    pub(super) fn kept(&self, stmts: &mut Vec<Stmt>, value: Expr) -> Expr {
        match value {
            Expr::Str(_)
            | Expr::Int(_)
            | Expr::Float(_)
            | Expr::Bool(_)
            | Expr::None
            | Expr::MachineConst { .. } => value,
            value => read(self.hold(stmts, value)),
        }
    }

    /// `list()`, an empty list, or `list(x)`, a new list of the items of
    /// the iterable `x`, in the list type that the checker gives the call.
    pub(super) fn list_builtin(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let class = self
            .rep_of(expr_shape(self.model(), call))
            .and_then(|rep| self.list_class(rep))
            .ok_or_else(|| self.unsupported_type(call, "a list of this type"))?;
        match (&call.arguments.args[..], &call.arguments.keywords[..]) {
            ([], []) => self.list_of_items(class, &[], self.site(call.range())),
            ([arg], []) if !arg.is_starred_expr() => {
                let value = self.items_expr(arg)?;
                if value.rep() != Rep::Object(class) {
                    return self.items_list(call, arg, value);
                }
                let copy = self.method_func(class, "copy").expect("List has copy");
                Ok(generated_call(
                    copy,
                    vec![value],
                    Rep::Object(class),
                    self.site(call.range()),
                ))
            }
            _ => Err(unsupported(call, "a call of list with these arguments")),
        }
    }

    /// The copy of the class `List` of the prelude whose objects `rep`
    /// holds, which may hold `None` too, and `None` for a rep of another
    /// type.
    pub(super) fn list_class(&self, rep: Rep) -> Option<ClassId> {
        rep.class()
            .filter(|class| self.is_copy(*class, PreludeClass::List))
    }

    /// Returns `true` if `class` is the copy of `copied`, `false` otherwise.
    pub(super) fn is_copy(&self, class: ClassId, copied: PreludeClass) -> bool {
        self.prelude_unit(copied.module())
            .is_some_and(|unit| self.copy_file(class) == Some(unit.file))
            && self.classes.borrow().get(class).name() == copied.name()
    }

    /// The copy of the class `List` of the prelude whose objects `rep`
    /// holds, and `None` for a rep that may hold `None` or of another type.
    pub(super) fn list_object(&self, rep: Rep) -> Option<ClassId> {
        match rep {
            Rep::Object(_) => self.list_class(rep),
            _ => None,
        }
    }

    /// The copy of the class `List` of the prelude.
    pub(super) fn list_copy(&self) -> Option<ClassId> {
        let unit = self.prelude_unit(PreludeClass::List.module())?;
        self.prelude_class_of(unit, PreludeClass::List.name())
    }

    /// The rep of each item of a list of `rep`, which may hold `None` too,
    /// and `None` for a rep of another type.
    pub(super) fn list_item_of(&self, rep: Rep) -> Option<Rep> {
        let args = self.copy_args(self.list_class(rep)?)?;
        Some(args.first().expect("the type of the items").rep)
    }
}

/// The index of the first starred item of `elts`, or its length when it
/// has none.
pub(super) fn first_starred(elts: &[ast::Expr]) -> usize {
    elts.iter()
        .position(ast::Expr::is_starred_expr)
        .unwrap_or(elts.len())
}
