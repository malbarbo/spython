//! The `str`, the `repr` and the `format` of an object.

use super::{Key, Kind};
use crate::Error;
use crate::cpython::Class;
use crate::ir::{ClassId, Expr, FUNCTION_REPR, FuncId, Place, Rep, Site, Stmt, VarId};
use crate::lower::build::{generated_call, own, param, read};
use crate::lower::enums::{NAME, VALUE};
use crate::lower::{HashSet, Lowering, unsupported};

/// The path of the module `reprlib` of CPython 3.13 on Linux.
const REPRLIB: &str = crate::cpython::lib_path!("reprlib.py");

/// The path of the module `collections` of CPython 3.13 on Linux, which
/// writes the methods of a `NamedTuple`.
const COLLECTIONS: &str = crate::cpython::lib_path!("collections/__init__.py");

impl<'a> Lowering<'a, '_> {
    /// The function that gives the `repr` of a value of `class` when
    /// `repr` is `true`, and the one that gives the `str` otherwise. An
    /// object of a subclass may have its own.
    pub(in crate::lower) fn class_conversion(&self, class: ClassId, repr: bool) -> FuncId {
        let key = if repr { Key::Repr } else { Key::Str };
        self.slot(class, key, vec![Rep::Object(class)], Rep::Str, Vec::new())
    }

    /// The function that gives the truth of a value of `class`. An object
    /// of a subclass may have its own.
    pub(in crate::lower) fn class_truth(&self, class: ClassId) -> FuncId {
        self.slot(
            class,
            Key::Truth,
            vec![Rep::Object(class)],
            Rep::Bool,
            Vec::new(),
        )
    }

    /// The function that gives the `hash` of a value of `class`. An object
    /// of a subclass may have its own.
    pub(in crate::lower) fn class_hash(&self, class: ClassId) -> FuncId {
        self.slot(
            class,
            Key::Hash,
            vec![Rep::Object(class)],
            Rep::I64,
            Vec::new(),
        )
    }

    /// The function that gives the `format` of a value of `class` with a
    /// format, a `str`. An object of a subclass may have its own.
    pub(in crate::lower) fn class_format(&self, class: ClassId) -> FuncId {
        self.slot(
            class,
            Key::Format,
            vec![Rep::Object(class), Rep::Str],
            Rep::Str,
            Vec::new(),
        )
    }

    /// The function that gives the `str` of an object of exactly `class`,
    /// which a member of an `Enum` writes as `Cor.VERDE`. The `str` of an
    /// object of a dataclass is its `repr`, and so is the one of an object
    /// of a class without `__str__`. The class `Enum` has its own.
    pub(super) fn exact_str(&self, class: ClassId) -> Result<FuncId, Error> {
        if let Some(func) = self.conversion(class, "__str__")? {
            return Ok(func);
        }
        let (name, kind, own_str, global_enum) = {
            let classes = self.classes.borrow();
            let declared = classes.get(class);
            let name = declared.name().to_owned();
            (name, declared.kind, declared.own_str, declared.global_enum)
        };
        if kind != Kind::Enum || global_enum {
            return self.exact_repr(class);
        }
        if let Some(func) = own_str {
            return Ok(func);
        }
        // The `str` of a member of an `IntEnum` is the one of its value.
        let text = if self.is_int_enum(class) {
            Expr::StrOf {
                operand: Box::new(self.own_field(class, VALUE)),
                site: Site::NONE,
            }
        } else {
            let named = |member: Expr| Expr::Concat {
                left: Box::new(Expr::Str(format!("{name}."))),
                right: Box::new(member),
                site: Site::NONE,
            };
            let value = self.repr_at(self.own_field(class, VALUE), Site::NONE)?;
            self.by_name(class, named, || Expr::Join {
                parts: vec![
                    Expr::Str(format!("{name}(")),
                    value,
                    Expr::Str(")".to_owned()),
                ],
                site: Site::NONE,
            })
        };
        let body = vec![Stmt::Return(Some(text))];
        let func = self.generated(vec![Rep::Object(class)], Rep::Str, body);
        self.classes.borrow_mut().get_mut(class).own_str = Some(func);
        Ok(func)
    }

    /// The text that `named` gives for the name of `own`, a member of
    /// `class`, and the one of `unnamed` for a pseudo-member of a flag
    /// without a name.
    fn by_name(
        &self,
        class: ClassId,
        named: impl FnOnce(Expr) -> Expr,
        unnamed: impl FnOnce() -> Expr,
    ) -> Expr {
        let name = self.own_field(class, NAME);
        if name.rep() == Rep::Str {
            return named(name);
        }
        Expr::IfElse {
            cond: Box::new(Expr::IsNone(Box::new(self.own_field(class, NAME)))),
            then: Box::new(unnamed()),
            else_: Box::new(named(Expr::Narrow {
                value: Box::new(name),
                rep: Rep::Str,
            })),
        }
    }

    /// The function that gives the `format` of an object of exactly
    /// `class` with a format, its `__format__`. Without one, the
    /// `__format__` of `Enum` formats the `str` of the object as a `str`,
    /// the one of `IntEnum` formats its value as an `int`, and the one of
    /// `object` takes only an empty format and gives the `str`.
    pub(super) fn exact_format(&self, class: ClassId) -> Result<FuncId, Error> {
        if let Some(method) = self.method(class, "__format__") {
            return Ok(method.func());
        }
        let (kind, own_format) = {
            let classes = self.classes.borrow();
            let declared = classes.get(class);
            (declared.kind, declared.own_format)
        };
        if let Some(func) = own_format {
            return Ok(func);
        }
        let text = generated_call(
            self.exact_str(class)?,
            vec![own(class)],
            Rep::Str,
            Site::NONE,
        );
        let spec = param(1, Rep::Str);
        let body = if self.is_int_enum(class) {
            let (name, global_enum) = {
                let classes = self.classes.borrow();
                let declared = classes.get(class);
                (Expr::Str(declared.name().to_owned()), declared.global_enum)
            };
            let value = self.own_field(class, VALUE);
            let text = if global_enum {
                let args = vec![text, value, spec, name];
                self.prelude_call_at("enum", "global_flag_format", args, Site::NONE)?
            } else {
                let args = vec![value, spec, name];
                self.prelude_call_at("format", "format_int_of", args, Site::NONE)?
            };
            vec![Stmt::Return(Some(text))]
        } else if kind == Kind::Enum {
            let text =
                self.prelude_call_at("format", "format_str", vec![text, spec], Site::NONE)?;
            vec![Stmt::Return(Some(text))]
        } else {
            let check = self.prelude_call_at(
                "format",
                "format_object",
                vec![self.type_name_of(class, own(class)), spec],
                Site::NONE,
            )?;
            vec![Stmt::Expr(check), Stmt::Return(Some(text))]
        };
        let func = self.generated(vec![Rep::Object(class), Rep::Str], Rep::Str, body);
        self.classes.borrow_mut().get_mut(class).own_format = Some(func);
        Ok(func)
    }

    /// The name of the class of `object`, an object of exactly `class`, as
    /// `type(x).__name__` gives it. A copy of a class of the prelude gives
    /// the name of its builtin with its method `type_name`, or else has the
    /// name of its class in lowercase, as `List` is `list`. A class of
    /// `exceptions.py` has the name of its builtin already.
    pub(in crate::lower) fn type_name_of(&self, class: ClassId, object: Expr) -> Expr {
        let file = self.copy_file(class);
        if let Some(method) = self.method(class, "type_name").filter(|_| file.is_some()) {
            let func = method.func.expect("a method without type variables");
            return self.call_own(func, object, Vec::new(), Site::NONE);
        }
        let classes = self.classes.borrow();
        let declared = classes.get(class);
        let name = match file.is_some_and(|file| !self.is_exceptions_file(file)) {
            true => declared.name().to_lowercase(),
            false => declared.name().to_owned(),
        };
        Expr::after(object, Expr::Str(name))
    }

    /// The function of the method `name` of `class`, `__str__` or
    /// `__repr__`, and `None` when neither the class nor a class that it
    /// descends from defines it. A dataclass takes no `__repr__` from its
    /// base.
    fn conversion(&self, class: ClassId, name: &str) -> Result<Option<FuncId>, Error> {
        let Some(method) = self.method(class, name) else {
            return Ok(None);
        };
        let func = method.func();
        let sig = self.funcs.borrow().get(func).clone();
        if sig.params.len() != 1 || sig.ret != Rep::Str {
            return Err(
                unsupported(method.def, "a conversion with these parameters")
                    .in_file(sig.unit.path),
            );
        }
        Ok(Some(func))
    }

    /// Returns `true` if the `str` of an object of `class` or of a
    /// subclass needs the `repr` of a function, `false` otherwise. With
    /// `repr`, the test is for the `repr` of the object.
    pub(in crate::lower) fn needs_function_repr(&self, class: ClassId, repr: bool) -> bool {
        self.descendants(class).into_iter().any(|class| {
            let own_str = !repr && self.method(class, "__str__").is_some();
            !own_str && !self.has_repr(class)
        })
    }

    /// Returns `true` if the `repr` of an object of exactly `class` needs
    /// no `repr` of a function, `false` otherwise. CPython writes a
    /// function with its address, which spython does not give it.
    pub(in crate::lower) fn has_repr(&self, class: ClassId) -> bool {
        self.has_repr_in(class, &mut HashSet::new())
    }

    /// [`Self::has_repr`], where `seen` holds the classes that the test
    /// already takes, as the class of a field of an object of its own class.
    fn has_repr_in(&self, class: ClassId, seen: &mut HashSet<ClassId>) -> bool {
        if !seen.insert(class) {
            return true;
        }
        // The items of a copy of the prelude are uniform values, which
        // have a `repr`.
        if self.copy_file(class).is_some() {
            return true;
        }
        let (kind, own_repr) = {
            let classes = self.classes.borrow();
            (
                classes.get(class).kind,
                classes.own_method(class, "__repr__").is_some(),
            )
        };
        // A `__repr__` of the program writes what it wants.
        if own_repr || !kind.is_dataclass() && self.method(class, "__repr__").is_some() {
            return true;
        }
        if kind == Kind::Plain {
            return true;
        }
        // The class of a tuple of a function of the builtins is the one of a
        // tuple of another function, which stops the program at its `repr`.
        let fields: Vec<Rep> = if kind == Kind::Tuple {
            let mut reps = self.field_reps(class);
            reps.retain(|rep| rep.func().is_none());
            reps
        } else {
            let classes = self.classes.borrow();
            classes
                .get(class)
                .fields
                .iter()
                .map(|(_, rep)| *rep)
                .collect()
        };
        fields.into_iter().all(|rep| self.rep_has_repr(rep, seen))
    }

    /// Returns `true` if the `repr` of a value of `rep` needs no `repr` of
    /// a function, `false` otherwise. A uniform value finds the `repr` of
    /// its class when the program runs.
    fn rep_has_repr(&self, rep: Rep, seen: &mut HashSet<ClassId>) -> bool {
        match rep {
            Rep::Func(_) => false,
            Rep::Object(class) | Rep::ObjectOrNone(class) => self
                .descendants(class)
                .into_iter()
                .all(|class| self.has_repr_in(class, seen)),
            _ => true,
        }
    }

    /// The function that gives the `repr` of an object of exactly `class`,
    /// which a member of an `Enum` writes as `<Cor.VERDE: 1>`, with the
    /// `repr` of its value.
    pub(super) fn exact_repr(&self, class: ClassId) -> Result<FuncId, Error> {
        if let Some(func) = self.conversion(class, "__repr__")? {
            return Ok(func);
        }
        let (def, kind, own_repr) = {
            let classes = self.classes.borrow();
            let declared = classes.get(class);
            (declared.statement, declared.kind, declared.own_repr)
        };
        if let Some(func) = own_repr {
            return Ok(func);
        }
        // A uniform value may hold an object whose fields hold a function.
        if !self.has_repr(class) {
            let text = Some(Expr::Str(FUNCTION_REPR.to_owned()));
            let body = vec![self.raise_stmt(Class::Limit, text, Site::NONE)];
            let func = self.generated(vec![Rep::Object(class)], Rep::Str, body);
            self.classes.borrow_mut().get_mut(class).own_repr = Some(func);
            return Ok(func);
        }
        let Some(def) = def else {
            return self.tuple_repr(class);
        };
        if let Some(owner) = self.writer(class, "__repr__") {
            return self.dataclass_repr(class, owner);
        }
        if kind == Kind::NamedTuple {
            return self.named_tuple_repr(class);
        }
        let name = def.name.to_string();
        if kind == Kind::Plain {
            let args = vec![
                Expr::Str(self.classes.borrow().get(class).full_name()),
                self.identity(own(class), Site::NONE),
            ];
            let repr = self.prelude_call_at("format", "default_repr", args, Site::NONE)?;
            let body = vec![Stmt::Return(Some(repr))];
            let func = self.generated(vec![Rep::Object(class)], Rep::Str, body);
            self.classes.borrow_mut().get_mut(class).own_repr = Some(func);
            return Ok(func);
        }
        if self.classes.borrow().get(class).global_enum {
            return self.global_flag_repr(class);
        }
        // The local after the object holds the `repr` of the value, which
        // both texts write.
        let value = self.repr_at(self.own_field(class, VALUE), Site::NONE)?;
        let held = (Place::Local(VarId::new(1)), value.rep());
        let named = |member: Expr| Expr::Join {
            parts: vec![
                Expr::Str(format!("<{name}.")),
                member,
                Expr::Str(": ".to_owned()),
                read(held),
                Expr::Str(">".to_owned()),
            ],
            site: Site::NONE,
        };
        let text = self.by_name(class, named, || Expr::Join {
            parts: vec![
                Expr::Str(format!("<{name}: ")),
                read(held),
                Expr::Str(">".to_owned()),
            ],
            site: Site::NONE,
        });
        let body = vec![
            Stmt::Assign {
                targets: vec![held.0],
                value,
            },
            Stmt::Return(Some(text)),
        ];
        let func = self.reserve(vec![Rep::Object(class)], Rep::Str);
        self.define_with(func, false, &[held.1], body);
        self.classes.borrow_mut().get_mut(class).own_repr = Some(func);
        Ok(func)
    }

    /// The function that gives the `repr` of a member of `class`, the
    /// `IntFlag` with `global_enum`, as `re.IGNORECASE|re.MULTILINE`.
    fn global_flag_repr(&self, class: ClassId) -> Result<FuncId, Error> {
        let (name, module) = {
            let classes = self.classes.borrow();
            let declared = classes.get(class);
            (
                declared.name().to_owned(),
                declared.unit().name().to_owned(),
            )
        };
        let args = vec![
            Expr::Str(module),
            Expr::Str(name),
            self.own_field(class, NAME),
            self.own_field(class, VALUE),
        ];
        let repr = self.prelude_call_at("enum", "global_flag_repr", args, Site::NONE)?;
        let func = self.generated(
            vec![Rep::Object(class)],
            Rep::Str,
            vec![Stmt::Return(Some(repr))],
        );
        self.classes.borrow_mut().get_mut(class).own_repr = Some(func);
        Ok(func)
    }

    /// The function that gives the `repr` of an object of `class`, a
    /// `NamedTuple`, which writes `P(x=1, y=2)` with the `repr` of each
    /// field. The `__repr__` of `collections` writes no `...` for an object
    /// inside its own `repr`, so a list among the fields stops the
    /// recursion.
    fn named_tuple_repr(&self, class: ClassId) -> Result<FuncId, Error> {
        let (def, fields) = {
            let classes = self.classes.borrow();
            let declared = classes.get(class);
            (declared.def(), declared.fields.clone())
        };
        let func = self.reserve(vec![Rep::Object(class)], Rep::Str);
        // A field may hold an object of the class itself.
        self.classes.borrow_mut().get_mut(class).own_repr = Some(func);
        let indent = " ".repeat(37);
        let site = self.add_site(
            format!("{COLLECTIONS}\n__repr__"),
            471,
            format!(
                "  File \"{COLLECTIONS}\", line 471, in __repr__\n    \
                 return self.__class__.__name__ + repr_fmt % self\n\
                 {indent}~~~~~~~~~^~~~~~\n"
            ),
        );
        let mut parts = vec![Expr::Str(format!("{}(", def.name))];
        for (i, (name, _)) in fields.iter().enumerate() {
            let separator = if i > 0 { ", " } else { "" };
            parts.push(Expr::Str(format!("{separator}{name}=")));
            let field = u32::try_from(i).expect("fewer than 2^32 fields");
            parts.push(self.repr_at(self.own_field(class, field), site)?);
        }
        parts.push(Expr::Str(")".to_owned()));
        self.define(
            func,
            true,
            vec![Stmt::Return(Some(Expr::Join { parts, site }))],
        );
        Ok(func)
    }

    /// The function that gives the `repr` of a tuple of `class`, which
    /// writes `(1, 'a')`, `(1,)` and `()`. A tuple inside its own `repr`,
    /// which a list among its items may hold, writes `(...)`, as in
    /// CPython.
    fn tuple_repr(&self, class: ClassId) -> Result<FuncId, Error> {
        let count = self.field_count(class);
        let body = if count == 0 {
            Expr::Str("()".to_owned())
        } else {
            let mut parts = vec![Expr::Str("(".to_owned())];
            for field in 0..count {
                if field > 0 {
                    parts.push(Expr::Str(", ".to_owned()));
                }
                let field = u32::try_from(field).expect("fewer than 2^32 items");
                parts.push(self.repr_at(self.own_field(class, field), Site::NONE)?);
            }
            let end = if count == 1 { ",)" } else { ")" };
            parts.push(Expr::Str(end.to_owned()));
            let text = Expr::Join {
                parts,
                site: Site::NONE,
            };
            // Only an item that holds an object may hold the tuple again.
            let primitive = self.field_reps(class).iter().all(|rep| {
                matches!(
                    rep,
                    Rep::Int | Rep::Float | Rep::Bool | Rep::Str | Rep::None | Rep::StrOrNone
                )
            });
            if primitive {
                text
            } else {
                Expr::IfElse {
                    cond: Box::new(Expr::InRepr(Box::new(own(class)))),
                    then: Box::new(Expr::Str("(...)".to_owned())),
                    else_: Box::new(Expr::DuringRepr {
                        object: Box::new(own(class)),
                        value: Box::new(text),
                    }),
                }
            }
        };
        let func = self.generated(
            vec![Rep::Object(class)],
            Rep::Str,
            vec![Stmt::Return(Some(body))],
        );
        self.classes.borrow_mut().get_mut(class).own_repr = Some(func);
        Ok(func)
    }

    /// The site of the call in the function `wrapper` of `reprlib`, and the
    /// site of the code of the `__repr__` of `class`, a dataclass.
    pub(super) fn repr_sites(&self, class: ClassId) -> (Site, Site) {
        let wrapper = self.add_site(
            format!("{REPRLIB}\nwrapper"),
            21,
            format!(
                "  File \"{REPRLIB}\", line 21, in wrapper\n    result = user_function(self)\n"
            ),
        );
        let repr = self.dataclass_site(class, "__repr__", 0);
        (wrapper, repr)
    }

    /// The function that gives the `str`, or the `repr` when `repr` is
    /// `true`, of an object of `class` or `None`. The function has no
    /// frame, and the conversion of the object has the frame of the call.
    pub(in crate::lower) fn or_none_conversion(
        &self,
        class: ClassId,
        repr: bool,
    ) -> Result<FuncId, Error> {
        if let Some(func) = *self.classes.borrow_mut().get_mut(class).or_none(repr) {
            return Ok(func);
        }
        let convert = self.class_conversion(class, repr);
        let param = || param(0, Rep::ObjectOrNone(class));
        let body = vec![Stmt::Return(Some(Expr::IfElse {
            cond: Box::new(Expr::IsNone(Box::new(param()))),
            then: Box::new(Expr::Str("None".to_owned())),
            else_: Box::new(generated_call(
                convert,
                vec![Expr::Narrow {
                    value: Box::new(param()),
                    rep: Rep::Object(class),
                }],
                Rep::Str,
                Site::NONE,
            )),
        }))];
        let func = self.generated(vec![Rep::ObjectOrNone(class)], Rep::Str, body);
        *self.classes.borrow_mut().get_mut(class).or_none(repr) = Some(func);
        Ok(func)
    }
}

/// Returns `true` if `name` is `__str__`, `__repr__` or `__format__`, the
/// methods that give the text of an object, `false` otherwise.
pub(super) fn is_conversion(name: &str) -> bool {
    matches!(name, "__str__" | "__repr__" | "__format__")
}
