//! The iterators of the prelude, whose classes extend `Iter[T]` of the
//! module `iterators`, and the builtins that make one, as `enumerate`. A
//! `for` over an iterator calls its method `next`, which gives `True` and
//! the next item, or `False` past the last one.

use super::shapes::{ClassId as CheckerClass, Shape, expr_shape, function_info};
use ruff_python_ast as ast;
use ruff_text_size::Ranged;
use ty_module_resolver::KnownModule;

use super::call::{is_builtins, is_module};
use super::class::{generated_call, param, widen};
use super::structural::{Kind, Method, Structure, loop_item};
use super::{Lowering, class, read, read_held, unsupported};
use crate::Error;
use crate::cpython::Class;
use crate::ir::{ClassId, CmpOp, Expr, FuncId, Place, Rep, Site, Stmt};

impl<'a> Lowering<'a, '_> {
    /// The module of the prelude, the name of the class and its type
    /// arguments that stand for `class` with `args`, a class of the stubs
    /// of the builtins, and `None` for another class. A `zip` of `n`
    /// iterables has the class `Zip<n>`, with the types of the items of its
    /// tuples.
    pub(super) fn builtin_iterator<'s>(
        &self,
        class: &CheckerClass,
        args: &'s [Shape],
    ) -> Option<(&'static str, &'static str, &'s [Shape])> {
        let db = self.model().db();
        if is_module(db, class.file, KnownModule::CollectionsAbcInternal) {
            return match class.name.as_str() {
                "dict_keys" => Some(("dict", "DictKeys", args)),
                "dict_values" => Some(("dict", "DictValues", args)),
                "dict_items" => Some(("dict", "DictItems", args)),
                _ => None,
            };
        }
        if !is_builtins(db, class.file) {
            return None;
        }
        match (class.name.as_str(), args) {
            ("reversed", _) => Some(("iterators", "Iter", args)),
            (name, _) if let Some((module, class)) = builtin_collection(name) => {
                Some((module, class, args))
            }
            ("enumerate", _) => Some(("iterators", "Enumerate", args)),
            ("map", _) => Some(("iterators", "Map", args)),
            ("filter", _) => Some(("iterators", "Filter", args)),
            ("zip", [Shape::Tuple(items)]) => {
                let name =
                    ["Zip1", "Zip2", "Zip3", "Zip4", "Zip5"].get(items.len().checked_sub(1)?)?;
                Some(("iterators", name, items.as_slice()))
            }
            _ => None,
        }
    }

    /// Returns `true` if `class` is a copy of `Iter` of the prelude or
    /// descends from one, `false` otherwise.
    pub(super) fn is_iterator(&self, class: ClassId) -> bool {
        self.iter_base(class).is_some()
    }

    /// The copy of `Iter` of the prelude that `class` is or descends from,
    /// and `None` for a class that is no iterator.
    fn iter_base(&self, class: ClassId) -> Option<ClassId> {
        self.classes
            .borrow()
            .chain(class)
            .find(|class| self.is_copy(*class, "iterators", "Iter"))
    }

    /// The type of the items of a builtin iterator of `class` with the
    /// types `args`, as the `__next__` of its stub gives them.
    pub(super) fn iterator_item_shape(
        &self,
        class: &CheckerClass,
        mut args: Vec<Shape>,
    ) -> Option<Shape> {
        let (module, name, _) = self.builtin_iterator(class, &args)?;
        match (module, name) {
            ("range", _) => Some(Shape::Int),
            ("iterators", "Enumerate") => Some(Shape::Tuple(vec![Shape::Int, args.pop()?])),
            ("iterators", name) if name.starts_with("Zip") => args.pop(),
            ("dict", "DictValues") => args.pop(),
            ("dict", "DictItems") => loop_item(Kind::ItemsView, args),
            _ => loop_item(Kind::Iterable, args),
        }
    }

    /// The rep of the items of an iterator of `rep`, and `None` for a rep of
    /// another type.
    pub(super) fn iterator_item(&self, rep: Rep) -> Option<Rep> {
        let Rep::Object(class) = rep else {
            return None;
        };
        if let Some(iter) = self.own_iter(class) {
            let it = self.funcs.borrow().get(iter).ret;
            return self.iterator_item(it);
        }
        if !self.is_iterator(class) {
            return None;
        }
        let next = self.method(class, "next")?.func();
        let step = self.funcs.borrow().get(next).ret.class()?;
        Some(self.classes.borrow().get(step).fields.get(1)?.1)
    }

    /// A new iterator over the value of `node`, an argument of a call, which
    /// runs.
    pub(super) fn iter_of(&self, node: &ast::Expr) -> Result<Expr, Error> {
        let value = self.expr(node)?;
        self.iter_from(node, value, self.site(node.range()))
    }

    /// The arguments of a call of a builtin, with a new iterator over each
    /// iterable. As in CPython, `iter` runs once every argument ran, so a
    /// change of a `dict` by a later argument does not break the iterator
    /// of the `dict`. `stmts` gets the arguments that run before the first
    /// iterator.
    fn iterator_args(
        &self,
        stmts: &mut Vec<Stmt>,
        args: Vec<IteratorArg>,
    ) -> Result<Vec<Expr>, Error> {
        let iterables = args
            .iter()
            .filter(|arg| matches!(arg, IteratorArg::Iterable(_)))
            .count();
        let wait = iterables > 1 || !matches!(args.last(), Some(IteratorArg::Iterable(_)));
        let mut held = Vec::new();
        for arg in args {
            let (node, value) = match arg {
                IteratorArg::Iterable(node) => (Some(node), self.expr(node)?),
                IteratorArg::Value(value) => (None, value),
            };
            let value = match wait {
                true => read(self.hold(stmts, value)),
                false => value,
            };
            held.push((node, value));
        }
        held.into_iter()
            .map(|(node, value)| match node {
                Some(node) => self.iter_from(node, value, self.site(node.range())),
                None => Ok(value),
            })
            .collect()
    }

    /// A new iterator over `value`, the value of `node`, and `value` itself
    /// when it is an iterator, as `iter` gives.
    pub(super) fn iter_from(
        &self,
        node: &ast::Expr,
        value: Expr,
        site: Site,
    ) -> Result<Expr, Error> {
        if let Some(protocol) = self.protocol_value(&value, node) {
            return self.protocol_iter(node, (value, protocol), false, site);
        }
        if let Rep::Object(class) = value.rep()
            && self.is_iterator(class)
        {
            return Ok(value);
        }
        if let Rep::Object(class) = value.rep()
            && self.program_method(class, "__iter__").is_some()
        {
            return self.iter_of_class(node, value, class, site);
        }
        if let Some(class) = self.flag_of(node) {
            return self.flag_iter(class, (value, node), site);
        }
        if value.rep() == Rep::Uniform
            && let Some(structure) = self.structure(node)
        {
            return Ok(self.structural_iter(
                (node, structure),
                value,
                Method::Iter { hinted: false },
                site,
            ));
        }
        self.method_iter(node, value, ("iter", "StrIter"), site)
    }

    /// The iterator of a loop over `value`, the value of `iter`. A loop of a
    /// comprehension has `twice`, since CPython 3.13 calls `iter` on the
    /// iterable and then on the iterator. Only an iterator of the program
    /// shows the second call.
    pub(super) fn loop_iter(
        &self,
        (iter, twice): (&ast::Expr, bool),
        value: Expr,
        site: Site,
    ) -> Result<Expr, Error> {
        match twice {
            true => self.iter_twice(iter, value, false, site),
            false => self.iter_from(iter, value, site),
        }
    }

    /// The iterator that `iter` gives for the iterator of `value`, the
    /// value of `node`. A builtin that makes a list of the iterator asks it
    /// for its length too, and has `hinted`, as [`Self::iter_hinted`] says.
    pub(super) fn iter_twice(
        &self,
        node: &ast::Expr,
        value: Expr,
        hinted: bool,
        site: Site,
    ) -> Result<Expr, Error> {
        if !self.program_iterators.get() {
            return self.iter_from(node, value, site);
        }
        let it = self.iter_value(node, value, site)?;
        self.iter_again(node, it, hinted, site)
    }

    /// Sets [`Self::program_iterators`] and [`Self::sized_iterables`] after
    /// the program declared its classes.
    pub(super) fn find_program_iterators(&self) {
        let has = |class, name| self.program_method(class, name).is_some();
        let iterators = self.all_classes().any(|class| has(class, "__next__"));
        self.program_iterators.set(iterators);
        let sized =
            (self.all_classes()).any(|class| has(class, "__iter__") && has(class, "__len__"));
        self.sized_iterables.set(sized);
    }

    /// The first `iter` of the first iterable of a generator expression,
    /// where `value` is the value of `iter`. The generator calls
    /// [`Self::iter_again`] on it.
    pub(super) fn first_iter(
        &self,
        iter: &ast::Expr,
        value: Expr,
        site: Site,
    ) -> Result<Expr, Error> {
        let program = self.program_iterators.get();
        let first = |value| match program {
            true => self.iter_value(iter, value, site),
            false => self.iter_from(iter, value, site),
        };
        let rep = match program {
            true => Rep::Uniform,
            false => Rep::Object(self.prelude_class_named("iterators", "Iter")),
        };
        let reps = self.union_reps(&value, iter);
        self.each_iter((iter, value), reps, rep, &first)
    }

    /// The iterator that `iter` gives for `value`, the value of `node`.
    /// When `value` is a uniform value of one of `reps`, each type gives its
    /// own iterator, as a value of `rep`.
    pub(super) fn each_iter(
        &self,
        (node, value): (&ast::Expr, Expr),
        reps: Option<Vec<Rep>>,
        rep: Rep,
        iter: &dyn Fn(Expr) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        let Some(reps) = reps else {
            return iter(value);
        };
        self.by_reps(self.site(node.range()), [(value, reps)], &|[value]| {
            (self.coerce(iter(value)?, rep))
                .ok_or_else(|| unsupported(node, "an iterable of this type"))
        })
    }

    /// `iter` of `value`, the value of `node`, where an iterator of the
    /// program stays as it is, or as a uniform value.
    fn iter_value(&self, node: &ast::Expr, value: Expr, site: Site) -> Result<Expr, Error> {
        if let Some(protocol) = self.protocol_value(&value, node) {
            let value = (value, Rep::Uniform);
            return self.protocol_unary(node, &protocol, value, move |this, node, object| {
                Ok(widen(this.iter_value(node, object, site)?, Rep::Uniform))
            });
        }
        if let Rep::Object(class) = value.rep()
            && self.program_method(class, "__iter__").is_some()
        {
            let it = self.special_unary_at(node, "__iter__", value, site)?;
            let iterator = match it.rep() {
                Rep::Object(it) => {
                    self.is_iterator(it) || self.program_method(it, "__next__").is_some()
                }
                Rep::Uniform => self.gives_iterator(class).is_some(),
                _ => false,
            };
            return match iterator {
                true => Ok(it),
                false => Err(unsupported(node, "an iterable of this type")),
            };
        }
        if value.rep() == Rep::Uniform
            && let Some(structure) = self.structure(node)
        {
            let (value, ret) = ((value, Vec::new()), (Rep::Uniform, None));
            let node = (node, structure);
            return Ok(self.structural_method(node, Method::IterValue, value, ret, site));
        }
        self.iter_from(node, value, site)
    }

    /// The iterator of the prelude that `iter` gives for `it`, which
    /// [`Self::iter_value`] gave for the value of `node`, with `hinted` as
    /// [`Self::iter_by`] takes it.
    pub(super) fn iter_again(
        &self,
        node: &ast::Expr,
        it: Expr,
        hinted: bool,
        site: Site,
    ) -> Result<Expr, Error> {
        if let Rep::Object(class) = it.rep() {
            if self.is_iterator(class) {
                return Ok(it);
            }
            let own = self.program_method(class, "__iter__").is_some();
            let classes = match own {
                true => vec![class],
                false => self.classes.borrow().descendants(class),
            };
            // The checker looks at the `__next__` of the iterator alone.
            let other = |class| {
                self.program_method(class, "__iter__").is_some()
                    && self.class_item_shape(class) != self.method_ret_shape(class, "__next__")
            };
            if classes.into_iter().any(other) {
                let what = "an iterator whose __iter__ gives other items";
                return Err(unsupported(node, what));
            }
            if own {
                return self.iter_by(node, it, hinted, site);
            }
        }
        // An iterator of a class without `__iter__` may be of a class that
        // extends it and has one.
        let structure = (self.iterated_shape(node))
            .and_then(|item| self.type_arg(item))
            .map(Structure::iterator)
            .ok_or_else(|| unsupported(node, "an iterable of this type"))?;
        let it = widen(it, Rep::Uniform);
        Ok(self.structural_iter((node, structure), it, Method::Iter { hinted }, site))
    }

    /// `iter(iterable)`, of `call`, as a value of the type that the checker
    /// gives the call. An iterator of the prelude gives itself, another
    /// iterable of the prelude a new iterator, and an object of the program
    /// what its `__iter__` gives.
    pub(super) fn iter_builtin(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let ([node], []) = (&*call.arguments.args, &*call.arguments.keywords) else {
            return Err(unsupported(call, "a call of iter with these arguments"));
        };
        let ret = self
            .rep_of(expr_shape(self.model(), call))
            .ok_or_else(|| unsupported(call, "an iterator of this type"))?;
        let value = self.expr(node)?;
        let site = self.site(call.range());
        let it = match self.structure(node) {
            _ if self.has_program_method(&value, "__iter__") => {
                self.special_unary(call, "__iter__", value)?
            }
            Some(structure) if value.rep() == Rep::Uniform => {
                let ret = (Rep::Uniform, None);
                let call = (value, Vec::new());
                self.structural_method((node, structure), Method::IterValue, call, ret, site)
            }
            _ => self.iter_from(node, value, site)?,
        };
        self.coerce(it, ret)
            .ok_or_else(|| unsupported(call, "an iterator of this type"))
    }

    /// The iterator over `value`, the value of `node`, that the method
    /// `method` of its class gives, or an object of `str_iter`, a class of
    /// the module `iterators`, for a `str`. A tuple of a fixed length goes
    /// as a tuple of the copy of `Tuple` for the join of its items. A value
    /// of another type is unsupported.
    fn method_iter(
        &self,
        node: &ast::Expr,
        mut value: Expr,
        (method, str_iter): (&str, &str),
        site: Site,
    ) -> Result<Expr, Error> {
        if let Some(class) = self.tuple_object(value.rep()) {
            if self.is_empty_tuple(class) {
                return Err(unsupported(node, "an iterable of this type"));
            }
            value = self.as_copy(node, value)?.1;
        }
        if value.rep() == Rep::Str {
            let class = self.prelude_class_named("iterators", str_iter);
            return Ok(self.new_copy(class, vec![value], site));
        }
        let Rep::Object(class) = value.rep() else {
            return Err(unsupported(node, "an iterable of this type"));
        };
        let func = match self.copy_file(class) {
            Some(_) => self.method_func(class, method),
            None => None,
        };
        let func = func.ok_or_else(|| unsupported(node, "an iterable of this type"))?;
        Ok(self.call_own(func, value, Vec::new(), site))
    }

    /// [`Self::iter_from`] for a builtin that asks for the length of the
    /// iterable first, as `list` and `tuple` do by `PyObject_LengthHint` of
    /// CPython 3.13. An object of the program with `__len__` gets a call of
    /// it after its `__iter__`.
    pub(super) fn iter_hinted(
        &self,
        node: &ast::Expr,
        value: Expr,
        site: Site,
    ) -> Result<Expr, Error> {
        if let Some(protocol) = self.protocol_value(&value, node) {
            return self.protocol_iter(node, (value, protocol), true, site);
        }
        if value.rep() == Rep::Uniform
            && let Some(structure) = self.structure(node)
            && !structure.kind.has_len()
        {
            return Ok(self.structural_iter(
                (node, structure),
                value,
                Method::Iter { hinted: true },
                site,
            ));
        }
        if !self.has_program_method(&value, "__iter__") {
            return self.iter_from(node, value, site);
        }
        if !self.has_program_method(&value, "__len__") {
            let own = self.subclasses_with(value.rep(), "__len__");
            if own.is_empty() {
                return self.iter_from(node, value, site);
            }
            return self.by_own_class(
                (value, own),
                (node, site),
                &|value| self.iter_from(node, value, site),
                &|object, _| self.iter_hinted(node, object, site),
            );
        }
        let class = value.rep().class().expect("a class of the program");
        self.hinted_iter_of_class(node, value, class, site)
    }

    /// [`Self::iter_hinted`] when `hinted` is `true`, and
    /// [`Self::iter_from`] otherwise.
    fn iter_by(
        &self,
        node: &ast::Expr,
        value: Expr,
        hinted: bool,
        site: Site,
    ) -> Result<Expr, Error> {
        match hinted {
            true => self.iter_hinted(node, value, site),
            false => self.iter_from(node, value, site),
        }
    }

    /// The iterator that the `__iter__` of `class`, a class of the program,
    /// gives for `object`.
    pub(super) fn iter_of_class(
        &self,
        node: &impl Ranged,
        object: Expr,
        class: ClassId,
        site: Site,
    ) -> Result<Expr, Error> {
        let it = self.special_unary_at(node, "__iter__", object, site)?;
        self.program_iter(node, class, it, site)
    }

    /// [`Self::iter_of_class`], with a call of the `__len__` of `class`
    /// after it.
    pub(super) fn hinted_iter_of_class(
        &self,
        node: &impl Ranged,
        object: Expr,
        class: ClassId,
        site: Site,
    ) -> Result<Expr, Error> {
        let mut stmts = Vec::new();
        let object = self.hold(&mut stmts, object);
        let it = self.iter_of_class(node, read(object), class, site)?;
        let it = self.hold(&mut stmts, it);
        stmts.push(Stmt::Expr(self.length_hint(node, read(object), site)?));
        Ok(Expr::block(stmts, read(it)))
    }

    /// The call of `__len__` of `object`, an object of a class of the
    /// program, for the length that a builtin asks for, which it does not
    /// keep. As in `PyObject_LengthHint`, a negative length raises
    /// `ValueError`, and a `TypeError` of `__len__` gives no length. The
    /// `try` goes in a function of its own, out of the loop of the caller.
    fn length_hint(&self, node: &impl Ranged, object: Expr, site: Site) -> Result<Expr, Error> {
        let rep = object.rep();
        let len = self.special_unary_at(node, "__len__", param(0, rep), site)?;
        let len = self
            .convert(len, Rep::Int, site)
            .ok_or_else(|| unsupported(node, "a __len__ that gives a value of this type"))?;
        let text = Expr::Str("__len__() should return >= 0".to_owned());
        let error =
            self.exception_object(self.exception_class(Class::ValueError), Some(text), site);
        let type_error = self.exception_class(Class::TypeError);
        let body = vec![Stmt::Try {
            body: vec![Stmt::If {
                cond: Expr::Compare(Box::new(len), vec![(CmpOp::Lt, Expr::Int(0))]),
                then: vec![Stmt::Raise { value: error, site }],
                else_: Vec::new(),
            }],
            handler: vec![Stmt::If {
                cond: self.instance_of_class(type_error),
                then: Vec::new(),
                else_: vec![Stmt::Reraise],
            }],
            else_: Vec::new(),
            frame: false,
        }];
        let func = self.generated(vec![rep], Rep::None, body);
        Ok(generated_call(func, vec![object], Rep::None, site))
    }

    /// The iterator over `value`, a value of `protocol` at `node`, as an
    /// object of `Iter`, as [`Self::iter_by`] gives it.
    fn protocol_iter(
        &self,
        node: &ast::Expr,
        (value, protocol): (Expr, CheckerClass),
        hinted: bool,
        site: Site,
    ) -> Result<Expr, Error> {
        let ret = Rep::Object(self.prelude_class_named("iterators", "Iter"));
        self.protocol_unary(node, &protocol, (value, ret), move |this, node, object| {
            this.iter_by(node, object, hinted, site)
        })
    }

    /// The iterator of the prelude over `it`, what the `__iter__` of
    /// `class`, a class of the program, gives for the value of `node`. An
    /// object of a class of the program goes in a `NextIter`, which calls
    /// its `__next__`, an iterator of the prelude stays, and a uniform value
    /// of `Iterator` goes to the function that does one or the other.
    pub(super) fn program_iter(
        &self,
        node: &impl Ranged,
        class: ClassId,
        it: Expr,
        site: Site,
    ) -> Result<Expr, Error> {
        match it.rep() {
            Rep::Object(iterator) if self.is_iterator(iterator) => Ok(it),
            Rep::Object(iterator) if let Some(next) = self.program_method(iterator, "__next__") => {
                self.next_iter(node, (it, iterator), next, site)
            }
            Rep::Uniform if let Some(structure) = self.gives_iterator(class) => {
                Ok(self.structural_iter((node, structure), it, Method::AsIter, site))
            }
            _ => Err(unsupported(node, "an iterable of this type")),
        }
    }

    /// The `NextIter` that calls `next`, the `__next__` of `it`, an object
    /// of `class`, a class of the program.
    pub(super) fn next_iter(
        &self,
        node: &impl Ranged,
        (it, class): (Expr, ClassId),
        next: class::Method<'a>,
        site: Site,
    ) -> Result<Expr, Error> {
        let next = self.bind_method(it, class, next);
        let class = self.prelude_class_named("iterators", "NextIter");
        self.try_new_copy(class, vec![next], site)
            .map_err(|_| unsupported(node, "an iterable of this type"))
    }

    /// The type that the `__iter__` of `class`, a class of the program,
    /// gives, when it is an `Iterator` of `typing`, and `None` otherwise.
    fn gives_iterator(&self, class: ClassId) -> Option<Structure> {
        (self.method_ret_shape(class, "__iter__"))
            .and_then(|shape| self.structure_of(shape))
            .filter(|structure| structure.kind == Kind::Iterator)
    }

    /// The type that the method `name` of `class`, a class of the program,
    /// gives, and `None` when the class has no such method or the checker
    /// gives it no type.
    fn method_ret_shape(&self, class: ClassId, name: &str) -> Option<Shape> {
        Some(self.method_shapes(class, name)?.1)
    }

    /// The types of the parameters of the method `name` of `class`, with
    /// `self`, and the type of its result, as [`Self::method_ret_shape`].
    pub(super) fn method_shapes(&self, class: ClassId, name: &str) -> Option<(Vec<Shape>, Shape)> {
        let method = self.program_method(class, name)?;
        let model = self.funcs.borrow().get(method.func()).unit.model;
        let info = function_info(model, method.def)?;
        let params = info.params.into_iter().map(|param| param.shape);
        Some((params.collect(), info.ret))
    }

    /// The type of the items that a `for` takes from an object of `class`,
    /// a class of the program with `__iter__`. The items are what the
    /// `__next__` of the iterator gives, or the items of an iterator of
    /// another type.
    pub(super) fn program_item_shape(&self, class: &CheckerClass) -> Option<Shape> {
        let class = *self.classes.borrow().ids.get(class)?;
        self.class_item_shape(class)
    }

    /// [`Self::program_item_shape`] for the class `class`.
    fn class_item_shape(&self, class: ClassId) -> Option<Shape> {
        let shape = self.method_ret_shape(class, "__iter__")?;
        let iterator = match &shape {
            Shape::Instance(iterator, _) => self.classes.borrow().ids.get(iterator).copied(),
            _ => None,
        };
        match iterator.and_then(|iterator| self.method_ret_shape(iterator, "__next__")) {
            Some(item) => Some(item),
            None => self.item_shape(shape),
        }
    }

    /// The rep of the items of an object of `class`, a class of the
    /// program, that its `__next__` gives when `next` is `true`, and that
    /// a `for` takes otherwise.
    pub(super) fn program_item(&self, class: ClassId, next: bool) -> Option<Rep> {
        self.rep_of(match next {
            true => self.method_ret_shape(class, "__next__"),
            false => self.class_item_shape(class),
        })
    }

    /// Returns `true` if `value` is an object of a class of the program
    /// with the method `name`, `false` otherwise.
    pub(super) fn has_program_method(&self, value: &Expr, name: &str) -> bool {
        matches!(value.rep(), Rep::Object(class) if self.program_method(class, name).is_some())
    }

    /// The classes with the method `name` that descend from the class of
    /// `rep`, a class of the program without it.
    pub(super) fn subclasses_with(&self, rep: Rep, name: &str) -> Vec<ClassId> {
        let Rep::Object(class) = rep else {
            return Vec::new();
        };
        (self.descendants(class).into_iter())
            .filter(|&class| self.program_method(class, name).is_some())
            .collect()
    }

    /// The method `iter` of `class`, a class of the prelude that is no
    /// iterator and gives one, and `None` for another class.
    pub(super) fn own_iter(&self, class: ClassId) -> Option<FuncId> {
        if self.copy_file(class).is_none() || self.is_iterator(class) {
            return None;
        }
        self.method_func(class, "iter")
    }

    /// Returns `true` if `class` is a view of the keys or of the items of a
    /// `dict`, `false` otherwise. CPython compares such a view as a `set`,
    /// which the compiler does not do yet.
    pub(super) fn is_set_view(&self, class: ClassId) -> bool {
        self.is_copy(class, "dict", "DictKeys") || self.is_copy(class, "dict", "DictItems")
    }

    /// The call of `method` on `object`, with `args` after it.
    pub(super) fn call_own(
        &self,
        method: FuncId,
        object: Expr,
        args: Vec<Expr>,
        site: Site,
    ) -> Expr {
        let rep = self.funcs.borrow().get(method).ret;
        let object = widen(object, self.self_rep(method));
        let args = std::iter::once(object).chain(args).collect();
        generated_call(method, args, rep, site)
    }

    /// `range(stop)`, `range(start, stop)` or `range(start, stop, step)`
    /// as a value, an object of `Range` of the prelude.
    pub(super) fn range_value(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let class = self.prelude_class_named("range", "Range");
        let args = Vec::from(self.range_args(call)?);
        Ok(self.new_copy(class, args, self.site(call.range())))
    }

    /// The start, the stop and the step of `call`, a call of `range`, in
    /// the order of the call. `range(stop)` starts at 0, and the step is 1
    /// without a third argument.
    pub(super) fn range_args(&self, call: &ast::ExprCall) -> Result<[Expr; 3], Error> {
        if !call.arguments.keywords.is_empty() {
            return Err(unsupported(call, "a range with these arguments"));
        }
        let args = call
            .arguments
            .args
            .iter()
            .map(|arg| self.int_operand(arg))
            .collect::<Result<Vec<_>, Error>>()?;
        let mut args = args.into_iter();
        match (args.next(), args.next(), args.next(), args.next()) {
            (Some(stop), None, None, None) => Ok([Expr::Int(0), stop, Expr::Int(1)]),
            (Some(start), Some(stop), None, None) => Ok([start, stop, Expr::Int(1)]),
            (Some(start), Some(stop), Some(step), None) => Ok([start, stop, step]),
            _ => Err(unsupported(call, "a range with these arguments")),
        }
    }

    /// The item `i` of `step`, the tuple of a found flag and an item that
    /// the method `next` of an iterator gives.
    pub(super) fn step_field(&self, step: (Place, Rep), i: usize) -> Expr {
        let object = read(step);
        let class = object.rep().class().expect("a tuple");
        self.field_at(object, class, i)
    }

    /// The call of the method `name` of `it`, an iterator, `next` or
    /// `__next__`, which finds the method of the exact class of the
    /// iterator when a class of the prelude extends the class of `it`.
    pub(super) fn iterator_call(&self, it: Expr, name: &str, site: Site) -> Expr {
        let class = it.rep().class().expect("an iterator");
        let method = self.method(class, name).expect("a method of Iter");
        self.call_own(self.dispatched(class, method), it, Vec::new(), site)
    }

    /// `next(it)` or `next(it, default)`, of `call`, over an iterator of the
    /// prelude or a uniform value of `Iterator`. The call without a default
    /// calls `__next__`, which raises `StopIteration` past the last item.
    /// With a default, an iterator of a known class calls `next`, and a
    /// uniform value catches the `StopIteration`, as CPython does. As in a
    /// `for`, the item may have another rep than the type that the checker
    /// gives it, as a tuple of `enumerate`.
    pub(super) fn next_builtin(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let (it, default) = match (&*call.arguments.args, &*call.arguments.keywords) {
            ([it], []) => (it, None),
            ([it, default], []) => (it, Some(default)),
            _ => return Err(unsupported(call, "a call of next with these arguments")),
        };
        let value = self.expr(it)?;
        let site = self.site(call.range());
        let rep_of = |node: &ast::Expr, shape| {
            self.rep_of(shape)
                .ok_or_else(|| unsupported(node, "next over a value of this type"))
        };
        let ret = || rep_of(call.func.as_ref(), expr_shape(self.model(), call));
        let protocol = self.protocol_value(&value, it);
        if protocol.is_some() || self.has_program_method(&value, "__next__") {
            let ret = ret()?;
            let next = |value| match &protocol {
                Some(protocol) => {
                    self.protocol_unary(call, protocol, (value, ret), move |this, call, v| {
                        this.next_of(call, v, ret)
                    })
                }
                None => self.next_of(call, value, ret),
            };
            return self.next_or_caught(call, (value, default), (ret, site), next);
        }
        let item_rep = rep_of(it, self.item_of(it))?;
        match value.rep() {
            Rep::Object(class) if self.is_iterator(class) => {}
            Rep::Uniform
                if let Some(structure) = self.structure(it)
                    && structure.kind == Kind::Iterator =>
            {
                let next = |value| {
                    let args = (value, Vec::new());
                    let ret = (item_rep, None);
                    Ok(self.structural_method((it, structure), Method::Next, args, ret, site))
                };
                return match default {
                    None => next(value),
                    Some(_) => self.next_or_caught(call, (value, default), (ret()?, site), next),
                };
            }
            _ => return Err(unsupported(it, "next over a value of this type")),
        }
        let as_item = |item: Expr| {
            self.convert(item, item_rep, site)
                .ok_or_else(|| unsupported(it, "next over a value of this type"))
        };
        let Some(default) = default else {
            return as_item(self.iterator_call(value, "__next__", site));
        };
        let ret = ret()?;
        let mut stmts = Vec::new();
        let it = self.hold(&mut stmts, value);
        let default = self.hold_value(&mut stmts, self.expr(default)?);
        let step = self.hold(&mut stmts, self.iterator_call(read(it), "next", site));
        let field = |i| self.step_field(step, i);
        let as_ret = |value: Expr| {
            self.coerce(value, ret)
                .map(Box::new)
                .ok_or_else(|| unsupported(call, "next with a default of this type"))
        };
        let value = Expr::IfElse {
            cond: Box::new(field(0)),
            then: as_ret(as_item(field(1))?)?,
            else_: as_ret(read_held(default))?,
        };
        Ok(Expr::block(stmts, value))
    }

    /// `next(value)`, of `call`, where `value` is an object of a class of
    /// the program with `__next__` or an iterator of the prelude, as a value
    /// of `ret`.
    fn next_of(&self, call: &ast::ExprCall, value: Expr, ret: Rep) -> Result<Expr, Error> {
        let site = self.site(call.range());
        let item = match value.rep() {
            _ if self.has_program_method(&value, "__next__") => {
                self.special_unary(call, "__next__", value)?
            }
            Rep::Object(class) if self.is_iterator(class) => {
                self.iterator_call(value, "__next__", site)
            }
            _ => return Err(unsupported(call, "next over a value of this type")),
        };
        self.convert(item, ret, site)
            .ok_or_else(|| unsupported(call, "a __next__ that gives a value of this type"))
    }

    /// `next(it, default)`, of `call`, as a value of `ret`, where `value`
    /// is the value of `it` and `next` gives the item of `next(it)` for the
    /// iterator that it takes. A `StopIteration` that `next` raises gives
    /// the default. The `try` goes in a function of its own, out of the
    /// loop of the caller, where it costs more. Without a default, the
    /// value is the one of `next`.
    fn next_or_caught(
        &self,
        call: &ast::ExprCall,
        (value, default): (Expr, Option<&ast::Expr>),
        (ret, site): (Rep, Site),
        next: impl FnOnce(Expr) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        let Some(default) = default else {
            return next(value);
        };
        let as_ret = |value: Expr| {
            self.coerce(value, ret)
                .ok_or_else(|| unsupported(call, "next with a default of this type"))
        };
        let mut stmts = Vec::new();
        let it = self.hold(&mut stmts, value);
        let default = self.hold_value(&mut stmts, self.expr(default)?);
        let mut params = vec![it.1];
        params.extend(default.map(|(_, rep)| rep));
        let given = match default {
            Some((_, rep)) => param(1, rep),
            None => Expr::None,
        };
        let stop = self.prelude_class_named("exceptions", "StopIteration");
        let body = vec![
            Stmt::Try {
                body: vec![Stmt::Return(Some(as_ret(next(param(0, it.1))?)?))],
                handler: vec![Stmt::If {
                    cond: self.instance_of_class(stop),
                    then: vec![Stmt::Return(Some(as_ret(given)?))],
                    else_: vec![Stmt::Reraise],
                }],
                else_: Vec::new(),
                frame: false,
            },
            Stmt::Unreachable,
        ];
        let func = self.generated(params, ret, body);
        let mut args = vec![read(it)];
        args.extend(default.map(read));
        Ok(Expr::block(stmts, generated_call(func, args, ret, site)))
    }

    /// `for target in iter` over `it`, an iterator of `iter`, with the code that
    /// `body` gives and the `else` of `else_`. A hidden variable holds what
    /// `next` gives, and the body reads its fields.
    pub(super) fn for_iter(
        &self,
        (target, iter): (&ast::Expr, &ast::Expr),
        it: Expr,
        site: Site,
        body: &mut dyn FnMut() -> Result<Vec<Stmt>, Error>,
        else_: &'a [ast::Stmt],
    ) -> Result<Vec<Stmt>, Error> {
        let body = |_, item| {
            let mut lowered = self.assign_to(target, self.loop_value(target, iter, item)?)?;
            lowered.extend(body()?);
            Ok(lowered)
        };
        let (stmts, _) = self.next_loop(it, site, body, || self.body(else_))?;
        Ok(stmts)
    }

    /// A loop over `it`, an iterator, with the code that `body` gives for
    /// the variable of the iterator and for an item, and then the `else`
    /// that `else_` gives. The second value is the variable of the iterator.
    pub(super) fn next_loop(
        &self,
        it: Expr,
        site: Site,
        body: impl FnOnce((Place, Rep), Expr) -> Result<Vec<Stmt>, Error>,
        else_: impl FnOnce() -> Result<Vec<Stmt>, Error>,
    ) -> Result<(Vec<Stmt>, (Place, Rep)), Error> {
        let mut stmts = Vec::new();
        let it = self.hold(&mut stmts, it);
        let mut next = Vec::new();
        let step = self.hold(&mut next, self.iterator_call(read(it), "next", site));
        let body = body(it, self.step_field(step, 1))?;
        stmts.push(Stmt::While {
            cond: Expr::block(next, self.step_field(step, 0)),
            body,
            else_: else_()?,
        });
        Ok((stmts, it))
    }

    /// `enumerate(iterable)` or `enumerate(iterable, start)`, an object of
    /// `Enumerate` of the prelude over an iterator of `iterable`.
    pub(super) fn enumerate(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let (iterable, start) = match (&*call.arguments.args, &*call.arguments.keywords) {
            ([iterable], []) => (iterable, None),
            ([iterable, start], []) => (iterable, Some(start)),
            ([iterable], [keyword])
                if keyword
                    .arg
                    .as_ref()
                    .is_some_and(|arg| arg.as_str() == "start") =>
            {
                (iterable, Some(&keyword.value))
            }
            _ => return Err(unsupported(call, "this call of enumerate")),
        };
        let class = self
            .copy_of(call)
            .ok_or_else(|| unsupported(call, "this call of enumerate"))?;
        let mut args = vec![IteratorArg::Iterable(iterable)];
        if let Some(start) = start {
            args.push(IteratorArg::Value(self.int_operand(start)?));
        }
        let mut stmts = Vec::new();
        let mut args = self.iterator_args(&mut stmts, args)?;
        if start.is_none() {
            args.push(Expr::Int(0));
        }
        self.new_iterator(call, class, stmts, args)
    }

    /// `zip` of one to five iterables, and `strict`, an object of a class
    /// `Zip<n>` of the prelude over an iterator of each iterable.
    pub(super) fn zip(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let strict = match &*call.arguments.keywords {
            [] => None,
            [keyword]
                if keyword
                    .arg
                    .as_ref()
                    .is_some_and(|arg| arg.as_str() == "strict") =>
            {
                Some(&keyword.value)
            }
            _ => return Err(unsupported(call, "this call of zip")),
        };
        let class = self
            .copy_of(call)
            .ok_or_else(|| unsupported(call, "this call of zip"))?;
        let mut args: Vec<IteratorArg> = call
            .arguments
            .args
            .iter()
            .map(IteratorArg::Iterable)
            .collect();
        if let Some(strict) = strict {
            let value = self.expr(strict)?;
            args.push(IteratorArg::Value(self.truth(value, strict, strict)?));
        }
        let mut stmts = Vec::new();
        let mut args = self.iterator_args(&mut stmts, args)?;
        if strict.is_none() {
            args.push(Expr::Bool(false));
        }
        self.new_iterator(call, class, stmts, args)
    }

    /// `map` of a function and one to five iterables, an object of a class
    /// `Map<n>` of the prelude over an iterator of each iterable. The items
    /// of each iterator go to the function, whose results come out.
    pub(super) fn map(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let (func, iterables) = match (&*call.arguments.args, &*call.arguments.keywords) {
            ([func, iterables @ ..], []) if (1..=5).contains(&iterables.len()) => (func, iterables),
            _ => return Err(unsupported(call, "this call of map")),
        };
        self.copy_of(call)
            .ok_or_else(|| unsupported(call, "this call of map"))?;
        // The compiler takes a builtin as the function of map with one
        // iterable alone.
        let item = match iterables {
            [iterable] => self.item_of(iterable),
            _ => None,
        };
        let func = IteratorArg::Value(self.func_arg(func, item)?);
        let args = std::iter::once(func)
            .chain(iterables.iter().map(IteratorArg::Iterable))
            .collect();
        let mut stmts = Vec::new();
        let args = self.iterator_args(&mut stmts, args)?;
        let class = self.prelude_class_named("iterators", &format!("Map{}", iterables.len()));
        self.new_iterator(call, class, stmts, args)
    }

    /// `filter` of a function, or of `None`, and an iterable, an object of a
    /// class of the prelude that extends `Filter[T]`. With `None`, an item
    /// passes when it is true.
    pub(super) fn filter(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let ([func, iterable], []) = (&*call.arguments.args, &*call.arguments.keywords) else {
            return Err(unsupported(call, "this call of filter"));
        };
        self.copy_of(call)
            .ok_or_else(|| unsupported(call, "this call of filter"))?;
        if func.is_none_literal_expr() {
            let it = self.iter_of(iterable)?;
            let class = self.prelude_class_named("iterators", "FilterTrue");
            return self.new_iterator(call, class, Vec::new(), vec![it]);
        }
        let func = self.func_arg(func, self.item_of(iterable))?;
        let Rep::Func(ty) = func.rep() else {
            return Err(unsupported(call, "this call of filter"));
        };
        let ret = self.func_type_of(ty).ret;
        // A type variable never stands for `None`.
        if ret == Rep::None {
            return Err(unsupported(call, "this call of filter"));
        }
        let it = self.iter_of(iterable)?;
        let class = self.prelude_class_named("iterators", "FilterBy");
        self.new_iterator(call, class, Vec::new(), vec![func, it])
    }

    /// `reversed` of a `list`, a `tuple`, a `str`, a `dict` or a view of a
    /// `dict`, an iterator of the prelude that gives the items from the
    /// last one.
    pub(super) fn reversed(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let ([node], []) = (&*call.arguments.args, &*call.arguments.keywords) else {
            return Err(unsupported(call, "this call of reversed"));
        };
        let value = self.expr(node)?;
        let site = self.site(call.range());
        if value.rep() == Rep::Uniform
            && let Some(structure) = self.structure(node)
            && structure.kind == Kind::Sequence
        {
            let value = self.structural_iter((node, structure), value, Method::Reversed, site);
            return Ok(value);
        }
        // `reversed` gives what `__reversed__` of a class of the program
        // gives.
        if let Some(class) = value.rep().class()
            && self.program_method(class, "__reversed__").is_some()
        {
            let reversed = self.special_unary(call, "__reversed__", value)?;
            let rep = self
                .rep_of(expr_shape(self.model(), call))
                .ok_or_else(|| unsupported(call, "a value of this type"))?;
            return self.coerce(reversed, rep).ok_or_else(|| {
                unsupported(call, "a __reversed__ that gives a value of this type")
            });
        }
        self.method_iter(node, value, ("reversed", "StrRevIter"), site)
    }

    /// A new object of `class`, an iterator of the prelude, from `args`,
    /// for `call`, after `stmts`. An iterator whose items the parameter of
    /// `class` does not hold is unsupported, and so is a function, the
    /// first argument of `map` or `filter`, whose parameters have other
    /// types than the items.
    fn new_iterator(
        &self,
        call: &ast::ExprCall,
        class: ClassId,
        stmts: Vec<Stmt>,
        args: Vec<Expr>,
    ) -> Result<Expr, Error> {
        let funcs: Vec<bool> = args
            .iter()
            .map(|arg| matches!(arg.rep(), Rep::Func(_)))
            .collect();
        let site = self.site(call.range());
        let object = self.try_new_copy(class, args, site).map_err(|i| {
            match call.arguments.args.first() {
                Some(node) if funcs.get(i) == Some(&true) => {
                    unsupported(node, "a function whose parameters differ from the items")
                }
                _ => unsupported(call, "an iterator of this type"),
            }
        })?;
        Ok(Expr::block(stmts, object))
    }
}

/// An argument of a call of a builtin that takes iterators.
enum IteratorArg<'n> {
    /// An iterable, which the builtin takes an iterator of.
    Iterable(&'n ast::Expr),
    /// Another argument, which ran.
    Value(Expr),
}

/// The module of the prelude and the name of its class that stand for the
/// builtin class `name` of a collection, and `None` for another name.
pub(super) fn builtin_collection(name: &str) -> Option<(&'static str, &'static str)> {
    match name {
        "list" => Some(("list", "List")),
        "dict" => Some(("dict", "Dict")),
        "set" => Some(("set", "Set")),
        "frozenset" => Some(("set", "FrozenSet")),
        "range" => Some(("range", "Range")),
        _ => None,
    }
}
