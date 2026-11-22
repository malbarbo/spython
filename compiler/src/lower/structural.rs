//! The structural types of `typing`, as `Iterable[T]` and `Sequence[T]`,
//! whose values keep their own objects in the uniform rep. A call on such
//! a value is the call of a function that the compiler writes once it
//! knows every class that the program makes. The function has an arm for
//! each class whose objects the type takes, and the arm converts the
//! result to the rep of the function.

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};
use ty_module_resolver::KnownModule;
use ty_python_semantic::types::lowering::{ClassId as CheckerClass, Shape, expr_shape};

use super::call::is_module;
use super::class::{generated_call, if_exact, param, widen};
use super::{Lowering, TypeArg, unsupported};
use crate::Error;
use crate::ir::{ClassId, Expr, FuncId, Rep, Site, Stmt};

/// A function that calls a method on a uniform value of a structural type,
/// which [`Lowering::define_structural`] writes.
pub(super) struct Structural {
    call: Call,
    /// The node of the first call, where a refusal of the code points.
    node: TextRange,
    func: FuncId,
    /// The number of classes that the program made when the code of the
    /// function was written, and `None` before.
    with: Option<usize>,
}

/// What a [`Structural`] does, which tells two functions apart.
#[derive(Clone, PartialEq, Eq)]
struct Call {
    method: Method,
    /// The reps of the arguments after the value.
    args: Vec<Rep>,
    ret: Rep,
    /// The type of the items, for a method whose result holds items.
    item: Option<TypeArg>,
}

/// The method of a [`Structural`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Method {
    /// `iter`, which gives an iterator of the rep of the function.
    Iter,
    /// `reversed`, which gives an iterator of the rep of the function.
    Reversed,
    Len,
    /// `[]` with an `int`, which gives an item.
    Item,
    /// `[]` with the start, the stop and the step of a slice, each an `int`
    /// or `None`, which gives a sequence of the class of the value.
    Slice,
    /// `in`, whose argument runs before the value.
    Contains,
    /// `index`, with the start and the stop that the call gives.
    Index,
    Count,
}

impl Method {
    /// Returns `true` if the method belongs to `Sequence` and not to
    /// `Iterable`, `false` otherwise.
    fn of_sequence(self) -> bool {
        self != Method::Iter
    }

    /// Returns `true` if the result of the method holds items of the
    /// sequence, which a tuple of a fixed length converts, `false`
    /// otherwise.
    fn gives_items(self) -> bool {
        matches!(
            self,
            Method::Iter | Method::Reversed | Method::Item | Method::Slice
        )
    }
}

impl Lowering<'_, '_> {
    /// Returns `true` if `class` is a structural type of `typing` that the
    /// compiler takes, `Iterable` or `Sequence`, `false` otherwise.
    pub(super) fn is_structural(&self, class: &CheckerClass) -> bool {
        is_module(self.model().db(), class.file, KnownModule::Typing)
            && matches!(class.name.as_str(), "Iterable" | "Sequence")
    }

    /// The type of the items of `node`, a value of a structural type, with
    /// `true` for a `Sequence`, and `None` for a value of another type.
    fn structural_item(&self, node: &ast::Expr) -> Option<(TypeArg, bool)> {
        let Shape::Instance(class, args) = expr_shape(self.model(), node)? else {
            return None;
        };
        let ([item], true) = (&*args, self.is_structural(&class)) else {
            return None;
        };
        Some((self.type_arg(item.clone())?, class.name == "Sequence"))
    }

    /// The type of the items of `node`, a `Sequence`, and `None` for a
    /// value of another type.
    pub(super) fn sequence_item(&self, node: &ast::Expr) -> Option<TypeArg> {
        self.structural_item(node)
            .and_then(|(item, sequence)| sequence.then_some(item))
    }

    /// The copy of `Iter[T]` of the prelude for `node`, an `Iterable[T]`,
    /// and `None` for a value of another type.
    pub(super) fn structural_iterator(&self, node: &ast::Expr) -> Option<ClassId> {
        let (item, _) = self.structural_item(node)?;
        Some(self.prelude_class_named("iterators", "Iter", vec![item]))
    }

    /// The iterator of `iter`, a copy of `Iter[T]`, that `method`, `iter`
    /// or `reversed`, gives for `value`, a uniform value of `node`, an
    /// `Iterable[T]`.
    pub(super) fn structural_iter(
        &self,
        node: &ast::Expr,
        (value, iter): (Expr, ClassId),
        method: Method,
        site: Site,
    ) -> Expr {
        let item = self.structural_item(node).map(|(item, _)| item);
        let call = Call {
            method,
            args: Vec::new(),
            ret: Rep::Object(iter),
            item,
        };
        self.structural_call(node, call, vec![value], site)
    }

    /// The call of `method` on `value`, a uniform value of `node`, a
    /// `Sequence[T]`, with `args` after the value, as a value of `ret`.
    pub(super) fn sequence_call(
        &self,
        node: &ast::Expr,
        method: Method,
        (value, args): (Expr, Vec<Expr>),
        ret: Rep,
        site: Site,
    ) -> Expr {
        // A parameter of a function holds no value of `None`.
        let args: Vec<Expr> = (args.into_iter())
            .map(|arg| match arg.rep() {
                Rep::None => uniform(arg),
                _ => arg,
            })
            .collect();
        let call = Call {
            method,
            args: args.iter().map(Expr::rep).collect(),
            ret,
            item: (method.gives_items())
                .then(|| self.sequence_item(node))
                .flatten(),
        };
        let mut args = args;
        args.insert(0, value);
        self.structural_call(node, call, args, site)
    }

    /// `call`, the call of the method `attr` on `receiver`, a uniform value
    /// of a `Sequence`, which is `index` or `count`. The arguments run in
    /// order, after the value.
    pub(super) fn sequence_method(
        &self,
        call: &ast::ExprCall,
        attr: &ast::ExprAttribute,
        receiver: Expr,
    ) -> Result<Expr, Error> {
        let (method, most) = match attr.attr.as_str() {
            "index" => (Method::Index, 3),
            "count" => (Method::Count, 1),
            _ => return Err(unsupported(call, "a call of this method")),
        };
        let given = &call.arguments.args;
        if !call.arguments.keywords.is_empty() || given.is_empty() || given.len() > most {
            return Err(unsupported(call, "a call of this method"));
        }
        let mut args = vec![self.expr(given.first().expect("an argument"))?];
        for bound in given.get(1..).unwrap_or_default() {
            args.push(self.int_operand(bound)?);
        }
        let site = self.site(call.range());
        Ok(self.sequence_call(&attr.value, method, (receiver, args), Rep::Int, site))
    }

    /// The call of the function of `call` with `args`, the value first.
    /// The argument of `in` runs before the value.
    fn structural_call(&self, node: &ast::Expr, call: Call, args: Vec<Expr>, site: Site) -> Expr {
        let ret = call.ret;
        let contains = call.method == Method::Contains;
        let func = self.structural_func(node, call);
        match contains {
            true => Expr::Call {
                func,
                args: args.into_iter().rev().collect(),
                order: Some(vec![1, 0]),
                rep: ret,
                site: Some(site),
                check: None,
            },
            false => generated_call(func, args, ret, site),
        }
    }

    /// The function of `call`, which the lowering declares at the first
    /// call, the one of `node`.
    fn structural_func(&self, node: &ast::Expr, call: Call) -> FuncId {
        let known = self
            .structurals
            .borrow()
            .iter()
            .find(|known| known.call == call)
            .map(|known| known.func);
        known.unwrap_or_else(|| {
            let params = std::iter::once(Rep::Uniform)
                .chain(call.args.iter().copied())
                .collect();
            let func = self.reserve(params, call.ret);
            self.structurals.borrow_mut().push(Structural {
                call,
                node: node.range(),
                func,
                with: None,
            });
            func
        })
    }

    /// Writes the code of each function of [`Self::structural_func`] that
    /// does not know every class that the program makes. Returns `true` if
    /// it writes a function, `false` otherwise.
    pub(super) fn define_structural(&self) -> Result<bool, Error> {
        let mut defined = false;
        let mut i = 0;
        loop {
            let made = self.classes.borrow().instantiated.len();
            let Some((call, node, func, with)) = (self.structurals.borrow().get(i))
                .map(|known| (known.call.clone(), known.node, known.func, known.with))
            else {
                break;
            };
            if with != Some(made) {
                // An arm may make a class, as an adapter of an iterator, and
                // the function gets the arm of the class in the next round.
                if let Some(known) = self.structurals.borrow_mut().get_mut(i) {
                    known.with = Some(made);
                }
                let body = self.structural_body(&call, node)?;
                self.define(func, false, body);
                defined = true;
            }
            i += 1;
        }
        Ok(defined)
    }

    /// The code of the function of `call`, with an arm for a `str` and for
    /// each class that the program makes whose objects the method takes.
    /// The checker passes an object whose items the compiler does not
    /// convert, as a tuple that may be a `NamedTuple` or a function, and
    /// the code is unsupported at `node` when such a class has no arm.
    fn structural_body(&self, call: &Call, node: TextRange) -> Result<Vec<Stmt>, Error> {
        let value = || param(0, Rep::Uniform);
        let mut body = Vec::new();
        let text = || self.as_rep(value(), Rep::Str);
        if let Some(arm) = self.structural_arm(call, &text, node) {
            body.push(Stmt::If {
                cond: Expr::IsInstance {
                    value: Box::new(value()),
                    rep: Some(Rep::Str),
                    check: None,
                },
                then: vec![Stmt::Return(Some(arm))],
                else_: Vec::new(),
            });
        }
        let made: Vec<ClassId> = {
            let classes = self.classes.borrow();
            self.all_classes()
                .filter(|class| classes.instantiated.contains(class))
                .collect()
        };
        for class in made {
            if call.method.of_sequence() && !self.is_sequence(class) {
                continue;
            }
            let object = || Expr::AsExact {
                value: Box::new(value()),
                class,
            };
            match self.structural_arm(call, &object, node) {
                Some(arm) => body.push(if_exact(value, class, |_| vec![Stmt::Return(Some(arm))])),
                None if self.may_reach(class, call) => {
                    return Err(unsupported(&node, "an iterable whose items do not convert"));
                }
                None => {}
            }
        }
        body.push(Stmt::Unreachable);
        Ok(body)
    }

    /// Returns `true` if `class` is the class of a `list`, of a `tuple` or
    /// of a `range`, which a `Sequence` takes, `false` otherwise.
    fn is_sequence(&self, class: ClassId) -> bool {
        self.is_tuple_like(class)
            || self.list_object(Rep::Object(class)).is_some()
            || self.is_copy(class, "range", "Range")
    }

    /// The call of `call` on `object`, a `str` or an object of a class, as
    /// a value of the rep of the function, and `None` when the objects of
    /// the class do not give one.
    fn structural_arm(&self, call: &Call, object: Object, node: TextRange) -> Option<Expr> {
        let value = match call.method {
            Method::Iter => self.iter_arm(object(), call, ("iter", "StrIter"))?,
            Method::Reversed => self.iter_arm(object(), call, ("reversed", "StrRevIter"))?,
            Method::Len => self.len_arm(object()),
            Method::Item => self.item_arm(object(), call)?,
            Method::Slice => self.slice_arm(object(), call, node)?,
            Method::Contains => self.contains_arm(object, call),
            Method::Index => self.index_arm(object, call),
            Method::Count => self.count_arm(object, call),
        };
        self.coerce(value, call.ret)
    }

    /// The iterator that `method` gives for `object`, a `str` or an object
    /// of a class, or an object of `str_iter` for a `str`, and `None` for an
    /// object of a class that gives none. A tuple of a fixed length goes as
    /// a tuple of the copy of `Tuple` for the items of `call`.
    fn iter_arm(
        &self,
        object: Expr,
        call: &Call,
        (method, str_iter): (&str, &str),
    ) -> Option<Expr> {
        if object.rep() == Rep::Str {
            let class = self.prelude_class_named("iterators", str_iter, Vec::new());
            return Some(self.new_copy(class, vec![object], Site::NONE));
        }
        let class = object.rep().class()?;
        if self.is_iterator(class) {
            return (call.method == Method::Iter).then_some(object);
        }
        let (copy, object) = self.as_tuple_of(object, call)?;
        self.own_call(copy, method, object, Vec::new())
    }

    /// `object`, an object of a class, as an object of a copy of `Tuple`
    /// for the items of `call` when it is a tuple of a fixed length, with
    /// the class of the result.
    fn as_tuple_of(&self, object: Expr, call: &Call) -> Option<(ClassId, Expr)> {
        let class = object.rep().class()?;
        if !self.is_tuple(class) {
            return Some((class, object));
        }
        let copy = self.prelude_class_named("tuple", "Tuple", vec![call.item.clone()?]);
        Some((copy, self.items_as(object, copy)?))
    }

    /// The length of `object`, a `str` or an object of a sequence.
    fn len_arm(&self, object: Expr) -> Expr {
        let rep = object.rep();
        if rep == Rep::Str {
            return Expr::Len {
                operand: Box::new(object),
                site: Site::NONE,
            };
        }
        if let Some(class) = self.tuple_object(rep) {
            return self.tuple_len(object, class);
        }
        let class = rep.class().expect("a sequence");
        self.own_call(class, "__len__", object, Vec::new())
            .expect("a sequence with __len__")
    }

    /// The item of `object`, a `str` or an object of a sequence, at the
    /// `int` of `call`.
    fn item_arm(&self, object: Expr, call: &Call) -> Option<Expr> {
        let index = arg(call, 0);
        if object.rep() == Rep::Str {
            return Some(Expr::Index {
                value: Box::new(object),
                index: Box::new(index),
                site: Site::NONE,
            });
        }
        let (class, object) = self.as_tuple_of(object, call)?;
        self.own_call(class, "__getitem__", object, vec![index])
    }

    /// The slice of `object`, a `str` or an object of a sequence, by the
    /// start, the stop and the step of `call`, as a value of the class of
    /// `object`. A tuple of a fixed length gives a tuple of a copy of
    /// `Tuple`.
    fn slice_arm(&self, object: Expr, call: &Call, node: TextRange) -> Option<Expr> {
        let bounds = (0..3).map(|i| arg(call, i));
        if object.rep() == Rep::Str {
            let args = std::iter::once(object).chain(bounds).collect();
            return Some(self.sequence_prelude("str", "slice_step", args));
        }
        let (class, object) = self.as_tuple_of(object, call)?;
        let module = self.prelude_unit_of(self.copy_file(class)?).prelude?;
        let args = std::iter::once(object).chain(bounds).collect();
        self.module_call_at(module, &node, "slice_step", args, Site::NONE)
            .ok()
    }

    /// `x in object`, with the `x` of `call`, where `object` is a `str` or an
    /// object of a sequence. An `x` that the method of the class does not
    /// take goes to `sequence.contains` of the prelude, which compares it
    /// with each item.
    fn contains_arm(&self, object: Object, call: &Call) -> Expr {
        let x = || arg(call, 0);
        if object().rep() == Rep::Str {
            return match x().rep() {
                Rep::Str => self.sequence_prelude("str", "is_in", vec![x(), object()]),
                _ => {
                    self.sequence_prelude("sequence", "str_contains", vec![object(), uniform(x())])
                }
            };
        }
        self.own_method(object, "__contains__", vec![x()])
            .unwrap_or_else(|| {
                self.sequence_prelude(
                    "sequence",
                    "contains",
                    vec![uniform(object()), uniform(x())],
                )
            })
    }

    /// `object.index(x)`, with the `x`, the start and the stop of `call`,
    /// where `object` is a `str` or an object of a sequence. An `x` that
    /// the method of the class does not take goes to a function of the
    /// module `sequence` of the prelude, which compares it with each item.
    fn index_arm(&self, object: Object, call: &Call) -> Expr {
        let x = || arg(call, 0);
        let bound = |i: usize| match call.args.get(i) {
            Some(_) => uniform(arg(call, i)),
            None => uniform(Expr::None),
        };
        if object().rep() == Rep::Str {
            let (name, x) = match x().rep() {
                Rep::Str => (("str", "index"), x()),
                _ => (("sequence", "str_index_of"), uniform(x())),
            };
            let args = vec![object(), x, bound(1), bound(2)];
            return self.sequence_prelude(name.0, name.1, args);
        }
        let class = object().rep().class().expect("a sequence");
        let len = || self.len_arm(object());
        if self.is_copy(class, "range", "Range") {
            let given = call.args.len();
            if given > 1 {
                let given = Expr::Int(i32::try_from(given).expect("few arguments"));
                return self.sequence_prelude("sequence", "range_index_arguments", vec![given]);
            }
            return self
                .own_method(object, "index", vec![x()])
                .unwrap_or_else(|| {
                    let args = vec![uniform(object()), uniform(x()), len()];
                    self.sequence_prelude("sequence", "range_index", args)
                });
        }
        if let Some(own) = self.own_method(object, "index", vec![x(), bound(1), bound(2)]) {
            return own;
        }
        let name = match self.list_object(Rep::Object(class)) {
            Some(_) => "list_index",
            None => "tuple_index",
        };
        let args = vec![uniform(object()), uniform(x()), bound(1), bound(2), len()];
        self.sequence_prelude("sequence", name, args)
    }

    /// `object.count(x)`, with the `x` of `call`, where `object` is a `str`
    /// or an object of a sequence. An `x` that the method of the class does
    /// not take goes to `sequence.count` of the prelude.
    fn count_arm(&self, object: Object, call: &Call) -> Expr {
        let x = || arg(call, 0);
        if object().rep() == Rep::Str {
            return match x().rep() {
                Rep::Str => {
                    let args = vec![object(), x(), uniform(Expr::None), uniform(Expr::None)];
                    self.sequence_prelude("str", "count", args)
                }
                _ => {
                    self.sequence_prelude("sequence", "str_count_of", vec![object(), uniform(x())])
                }
            };
        }
        self.own_method(object, "count", vec![x()])
            .unwrap_or_else(|| {
                self.sequence_prelude("sequence", "count", vec![uniform(object()), uniform(x())])
            })
    }

    /// The call of the method `name` of the class of `object`, an object of
    /// a list, of a tuple or of a range, with `args`, and `None` for a tuple
    /// of a fixed length or when a parameter does not hold its argument.
    fn own_method(&self, object: Object, name: &str, args: Vec<Expr>) -> Option<Expr> {
        let class = object().rep().class()?;
        if self.is_tuple(class) {
            return None;
        }
        self.own_call(class, name, object(), args)
    }

    /// The call of the function `name` of the module `module` of the
    /// prelude with `args`, in the code of a function of a structural type.
    fn sequence_prelude(&self, module: &str, name: &str, args: Vec<Expr>) -> Expr {
        self.prelude_call_at(module, name, args, Site::NONE)
            .expect("a function of the prelude")
    }

    /// The call of the method `name` of `class`, a class of the prelude, on
    /// `object`, with `args`, and `None` when the class has no such method
    /// or a parameter does not hold its argument.
    fn own_call(&self, class: ClassId, name: &str, object: Expr, args: Vec<Expr>) -> Option<Expr> {
        self.copy_file(class)?;
        let func = self.method_func(class, name)?;
        let sig = self.funcs.borrow().get(func).clone();
        let args = args
            .into_iter()
            .zip(sig.params.get(1..)?)
            .map(|(arg, rep)| self.coerce(arg, *rep))
            .collect::<Option<Vec<_>>>()?;
        let object = widen(object, self.self_rep(func));
        Some(generated_call(
            func,
            std::iter::once(object).chain(args).collect(),
            sig.ret,
            Site::NONE,
        ))
    }

    /// Returns `true` if the checker may take an object of `class` as a
    /// value of the structural type of `call`, `false` otherwise.
    fn may_reach(&self, class: ClassId, call: &Call) -> bool {
        let Some(item) = &call.item else {
            return false;
        };
        let items = match self.is_tuple(class) {
            true => self.field_reps(class),
            false => match self.iterator_item(Rep::Object(class)) {
                Some(from) => vec![from],
                None => return false,
            },
        };
        items.into_iter().all(|from| self.may_widen(item.rep, from))
    }

    /// Returns `true` if the checker may take a value of `from` as a value
    /// of `to`, `false` otherwise. A variable of `to` may not hold the value,
    /// as a tuple that may be a `NamedTuple` in a tuple of another class,
    /// or a function in a function of another type.
    fn may_widen(&self, to: Rep, from: Rep) -> bool {
        if self.holds(to, from) || matches!((to, from), (Rep::Func(_), Rep::Func(_))) {
            return true;
        }
        let (Some(to), Some(from)) = (to.class(), from.class()) else {
            return false;
        };
        if self.is_tuple_like(to) && self.is_tuple_like(from) {
            let items = |class| match self.is_tuple(class) {
                true => self.field_reps(class),
                false => vec![self.copy_item(class)],
            };
            let (to_items, from_items) = (items(to), items(from));
            if self.is_tuple(to) && self.is_tuple(from) {
                return to_items.len() == from_items.len()
                    && (to_items.iter().zip(&from_items))
                        .all(|(to, from)| self.may_widen(*to, *from));
            }
            return from_items
                .iter()
                .all(|from| to_items.iter().all(|to| self.may_widen(*to, *from)));
        }
        if self.is_iterator(from) && self.is_copy(to, "iterators", "Iter") {
            let item = self.copy_args(to).map(|mut args| args.remove(0).rep);
            let from = self.iterator_item(Rep::Object(from));
            return item
                .zip(from)
                .is_some_and(|(to, from)| self.may_widen(to, from));
        }
        false
    }
}

/// The object of an arm of a function of a structural type, which the arm
/// may read more than once.
type Object<'o> = &'o dyn Fn() -> Expr;

/// The argument at `i` of the function of `call`, after the value.
fn arg(call: &Call, i: usize) -> Expr {
    param(i + 1, *call.args.get(i).expect("an argument of the call"))
}

/// `value` as a uniform value.
fn uniform(value: Expr) -> Expr {
    widen(value, Rep::Uniform)
}
