//! The program after lowering. Every Python decision is already made here,
//! and the emitter only translates.

use std::collections::BTreeMap;

use crate::cpython::Class;

/// The text of the stop of a program that writes a function, which CPython
/// writes with its address.
pub(crate) const FUNCTION_REPR: &str = "a function has no str, because spython gives it no address";

pub(crate) struct Program {
    pub body: Vec<Stmt>,
    /// The code that runs the doctests after the body, for a program that
    /// tests its file. An exception of the body ends such a program with
    /// the text of [`crate::cpython::RAISED_BEFORE_TESTS`] after the
    /// traceback.
    pub tests: Option<Vec<Stmt>>,
    /// The variables of the module, by their [`VarId`].
    pub vars: Vec<Var>,
    /// The functions of the module, by their [`FuncId`].
    pub funcs: Vec<Func>,
    /// The names that an import binds, by their [`ImportId`].
    pub imports: Vec<Import>,
    /// The classes of the module, by their [`ClassId`].
    pub classes: Vec<UserClass>,
    /// The types of the arrays of the program, by their [`ArrayId`].
    pub arrays: Vec<ArrayType>,
    /// The types of the functions that the program holds as values, by
    /// their [`FuncTypeId`].
    pub func_types: Vec<FuncType>,
    /// The frame of each place that can raise, by its [`Site`].
    pub sites: Vec<SiteFrame>,
    /// The function that gives the `repr` of a `str`, when the program
    /// gives the `repr` of a uniform value.
    pub str_repr: Option<FuncId>,
    /// The function that gives the `repr` of a function of the builtins,
    /// and `None` for another uniform value, when the program holds such a
    /// function.
    pub func_repr: Option<FuncId>,
    /// The base of each `IntEnum`, whose objects are `int`s of the uniform
    /// value with the value of their field `value`.
    pub int_member: Option<ClassId>,
    /// The class of the `int`s that do not fit in 31 bits, when the program
    /// may make one.
    pub big_int: Option<BigInt>,
    /// The objects that have a field for their identity, which the program
    /// asks for.
    pub identity: Identity,
    /// Whether the value of a function has a field for its identity, which
    /// the `hash` of a uniform value reads.
    pub func_identity: bool,
    /// The classes and the functions of `exceptions.py` that the emitter
    /// uses.
    pub raising: Raising,
    /// The class of the generators, when the program has a function with
    /// `yield`.
    pub generator: Option<GeneratorClass>,
    /// What the program asks of WASI besides its output.
    pub wasi: Wasi,
}

/// The least `int`, which has to fit in 31 bits.
pub const INT_MIN: i64 = -(1 << 30);

/// The largest `int`.
pub const INT_MAX: i64 = (1 << 30) - 1;

/// The field of a member of an `Enum` that holds its name.
pub const MEMBER_NAME: FieldId = FieldId(0);

/// The field of a member of an `Enum` that holds its value.
pub const MEMBER_VALUE: FieldId = FieldId(1);

/// The field of a member of a `StrEnum` that holds the `str` of the member.
pub const MEMBER_OWN: FieldId = FieldId(2);

/// What a program asks of WASI besides its output, so that the module
/// imports only the functions that it calls.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Wasi {
    /// Whether the program reads its arguments.
    pub args: bool,
    /// Whether the program reads the standard input.
    pub stdin: bool,
}

/// The class `BigInt` of `big.py`, with the function that the emitter
/// calls for its objects.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BigInt {
    pub class: ClassId,
    /// `compare(a: object, b: object) -> int`, which gives -1, 0 or 1 for
    /// the order of two values and 2 for two values without one, where one
    /// of them at least is an object of the class.
    pub compare: FuncId,
}

/// The class `Generator` of `iterators.py`, with the indices of the fields
/// that the emitter uses.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GeneratorClass {
    pub class: ClassId,
    pub state: FieldId,
    pub item: FieldId,
    pub frame: FieldId,
}

/// What the emitter needs of `exceptions.py` to raise an exception and to
/// write its traceback.
pub(crate) struct Raising {
    /// `Raisable`, the root of every exception, whose struct holds the
    /// traceback.
    pub root: ClassId,
    /// The class `spython`, whose exception stops the doctests.
    pub limit: ClassId,
    /// `last_line(e: Raisable) -> str`, the last line of the traceback.
    pub last_line: FuncId,
    /// `uncaught_line(e: Raisable) -> str`, the `last_line` of an exception
    /// that nothing caught, which stops for an exception of the parser of
    /// `re`.
    pub uncaught_line: FuncId,
    /// `SystemExit` together with `exit_code(e: SystemExit) -> tuple[int,
    /// str]`, for a program that creates an exception of a class that
    /// descends from `SystemExit`.
    pub exit: Option<(ClassId, FuncId)>,
    /// Whether the program sets the cause of an exception, so that each
    /// exception has the fields of its cause and of
    /// `__suppress_context__`, and the traceback follows the cause.
    pub chained: bool,
    /// Whether the program writes the context of an exception, so that a
    /// chain of contexts may have a cycle, and the raise has to break it.
    pub context_written: bool,
    /// The function that creates an exception of each class that the
    /// emitter raises, by the class. It takes the text of the argument, or
    /// `None` for an exception without an argument.
    pub news: BTreeMap<Class, FuncId>,
    /// The type of the functions that give a hint, together with the
    /// function that calls one, when the program has one.
    pub hint: Option<(FuncTypeId, FuncId)>,
}

/// A field of the header of an exception that the program reads or
/// writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Link {
    /// `__cause__`, an exception or `None`.
    Cause,
    /// `__context__`, an exception or `None`.
    Context,
    /// `__suppress_context__`, a `bool`.
    Suppress,
}

/// The objects that have a field for their identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Identity {
    /// The objects of the classes that descend from these roots, directly
    /// or not. No object has the field when the list is empty.
    Roots(Vec<ClassId>),
    /// Every object, because the program asks for the identity of a
    /// uniform value, whose class it does not know.
    All,
}

impl Identity {
    /// Marks the objects of the classes that descend from `root`, or every
    /// object when `root` is `None`.
    pub fn mark(&mut self, root: Option<ClassId>) {
        match (self, root) {
            (Identity::All, _) => {}
            (Identity::Roots(roots), Some(root)) => {
                if !roots.contains(&root) {
                    roots.push(root);
                }
            }
            (this, None) => *this = Identity::All,
        }
    }
}

pub(crate) struct SiteFrame {
    /// What the traceback writes for the frame.
    pub text: String,
    /// The id of the line of the frame, which two sites share when they are
    /// on the same line of the same function.
    pub line: u32,
}

/// A place in the program that can raise an exception.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SiteId(u32);

/// Where an exception of an instruction shows in a traceback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Site {
    /// At a place of the frame of the function.
    At(SiteId),
    /// At the call of the function, which has no frame.
    Caller,
    /// Nowhere, since the instruction raises nothing.
    Never,
}

/// The ids of the IR, each the index of what it names in its list.
macro_rules! id {
    ($($name:ident, $what:literal;)*) => {
        $(
            impl $name {
                pub fn new(index: usize) -> Self {
                    $name(u32::try_from(index).expect(concat!("fewer than 2^32 ", $what)))
                }

                pub fn index(self) -> usize {
                    self.0 as usize
                }
            }
        )*
    };
}

id! {
    SiteId, "sites";
    VarId, "variables";
    FuncId, "functions";
    ImportId, "imports";
    ModuleId, "modules";
    ClassId, "classes";
    FieldId, "fields";
    ArrayId, "types of arrays";
    FuncTypeId, "types of functions";
}

/// A variable of the module, or of a function, by its place in the list
/// of the variables of its scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct VarId(u32);

/// A module of the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct ModuleId(u32);

/// A variable of the module or of the function that runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    Global(VarId),
    Local(VarId),
}

pub(crate) struct Var {
    pub rep: Rep,
    /// `true` when the program asks whether the variable has a value, as in
    /// a read that may come before the first assignment.
    pub flagged: bool,
    /// The module of the variable when the program asks which globals of
    /// the module got a value first. Only a flagged variable of a module is
    /// ordered.
    pub ordered: Option<ModuleId>,
    /// What makes the cell of the variable. A variable lives in a cell when
    /// a function captures it from the code around the function, and the
    /// variable may change after the capture or may have no value at the
    /// capture. The function and the code share the cell.
    pub cell: Option<CellStart>,
    /// `true` for a variable that no name of the program reads, as the one
    /// that holds the tuple of `x, y = f()`.
    pub hidden: bool,
}

/// What makes the cell of a variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CellStart {
    /// The start of the function.
    Func,
    /// A [`Stmt::NewCell`], for a variable of a comprehension.
    Stmt,
}

/// A function of the module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct FuncId(u32);

/// A name of the module that an import binds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct ImportId(u32);

pub(crate) struct Import {
    /// As [`Var::ordered`].
    pub ordered: Option<ModuleId>,
}

/// A class of the module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct ClassId(u32);

/// A field of the objects of a class, by its place in
/// [`UserClass::fields`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct FieldId(u32);

/// A field of an object of a class.
#[derive(Clone, Copy)]
pub(crate) struct Field {
    pub rep: Rep,
    /// Whether the field may have no value, which only a class with `unset`
    /// allows. A read of such a field tests for a value first.
    pub optional: bool,
}

pub(crate) struct UserClass {
    /// As [`Var::ordered`].
    pub ordered: Option<ModuleId>,
    /// The class that the class extends, whose id may be greater. The
    /// fields of the base are the first fields of the class.
    pub base: Option<ClassId>,
    /// The fields of an object of the class, in order.
    pub fields: Vec<Field>,
    /// `true` for the class of a tuple of a fixed length or of a
    /// `NamedTuple`.
    pub tuple: bool,
    /// `true` when the program assigns the fields of an object.
    pub mutable: bool,
    /// `true` when an object starts with no value in its fields, which the
    /// `__init__` of the class assigns. A field of a reference is then
    /// nullable, and a read gives the value as one of its rep.
    pub unset: bool,
    /// The objects that the class has from the start, as the members of an
    /// `Enum` are, with a literal for each field.
    pub members: Vec<Vec<Literal>>,
    /// The function that gives the `str` of an object, when the program
    /// writes one.
    pub str: Option<FuncId>,
    /// The function that gives the `repr` of an object, when the program
    /// gives the `repr` of a uniform value.
    pub repr: Option<FuncId>,
    /// `true` when the `repr` of an object writes `...` for the object
    /// inside its own `repr`, as the `repr` of a dataclass and of a `dict`
    /// does.
    pub repr_guard: bool,
    /// The `__eq__` of a copy of a generic class of the prelude, which
    /// compares two objects of the class that are uniform values. The
    /// lowering of a `==` of uniform values knows only the classes of the
    /// program, since a later type may make a new copy.
    pub copy_eq: Option<FuncId>,
    /// The function that tells whether a tuple of the class is equal to a
    /// uniform value, for the class of a tuple, which the `==` of two
    /// uniform values calls when the left one is a tuple of the class.
    pub tuple_eq: Option<FuncId>,
}

/// A type of array of the program, which the rep of its items tells apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct ArrayId(u32);

pub(crate) struct ArrayType {
    /// The rep of each item of an array of the type.
    pub item: Rep,
}

/// A type of function of the program, which the reps of its parameters
/// and of its result tell apart, with the count of its last parameters
/// that have a default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct FuncTypeId(u32);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct FuncType {
    pub params: Vec<Rep>,
    pub ret: Rep,
    /// How many of the last parameters have a default, which a value of
    /// the type holds, from the last parameter to the first. A value of a
    /// type with more defaults is also a value of the type with fewer.
    pub defaults: usize,
}

/// What the value of a function is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ValueKind {
    /// A function of the program.
    Plain,
    /// A bound method, whose captures are the object and the number of
    /// the name of the method.
    Bound,
    /// A method of an object of a class that CPython writes in C, as
    /// `xs.append`, with the captures of [`ValueKind::Bound`].
    BuiltinMethod,
    /// An adapter, whose capture is the function that it calls.
    Adapter,
}

pub(crate) enum Func {
    /// A call of the function calls this one in its place, with the same
    /// arguments. The first parameter of this one may be of a class that
    /// the one of the function descends from.
    Alias(FuncId),
    Code(FuncCode),
}

impl Func {
    pub fn code(&self) -> Option<&FuncCode> {
        match self {
            Func::Alias(_) => None,
            Func::Code(code) => Some(code),
        }
    }

    pub fn code_mut(&mut self) -> Option<&mut FuncCode> {
        match self {
            Func::Alias(_) => None,
            Func::Code(code) => Some(code),
        }
    }
}

/// A function with code of its own.
pub(crate) struct FuncCode {
    pub role: Role,
    /// As [`Var::ordered`].
    pub ordered: Option<ModuleId>,
    /// `false` for a function of the prelude, which has no frame in a
    /// traceback, as a builtin of CPython has none. Its code has no site,
    /// and an exception that it raises has the site of the call.
    pub frame: bool,
    /// The first variables are the parameters, in order.
    pub params: u32,
    pub vars: Vec<Var>,
    pub ret: Rep,
    /// The form of the tuple that the function gives as values of the
    /// wasm, when each `return` of it gives a new tuple. The call makes the
    /// tuple from the values.
    pub spread: Option<Spread>,
    pub body: Vec<Stmt>,
}

/// What runs the code of a function.
pub(crate) enum Role {
    /// A call that names the function.
    Plain,
    /// A call of a value of the type of function `ty`, which the code takes
    /// before its parameters.
    Value {
        ty: FuncTypeId,
        /// The variables that the value holds for the code, which
        /// [`Expr::Capture`] reads.
        captures: Vec<Capture>,
        /// What the value is, for a value that the module tells apart from
        /// the others.
        kind: ValueKind,
    },
    /// A generator, for the body of a function with `yield`. The code is
    /// the one of a value of `ty` that takes a generator and returns a
    /// `bool`, as the field `resume` of `Generator` says. The last captures
    /// give the parameters their values when the body starts.
    Generator {
        ty: FuncTypeId,
        captures: Vec<Capture>,
    },
}

/// The form of a tuple as values of the wasm, one for each field with a
/// value, and for a field that spreads one for each of its own values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Spread {
    /// The class of the tuple.
    pub class: ClassId,
    /// The form of each field that holds a tuple and spreads, and `None`
    /// for a field that is one value.
    pub fields: Vec<Option<Spread>>,
}

impl Spread {
    /// The rep of each value of the wasm of a tuple of the form, in order.
    /// A field that spreads gives the values of its own fields, and a field
    /// of the rep `None` gives none.
    pub fn leaves(&self, classes: &[UserClass]) -> Vec<Rep> {
        let mut reps = Vec::new();
        self.add_leaves(classes, &mut reps);
        reps
    }

    fn add_leaves(&self, classes: &[UserClass], reps: &mut Vec<Rep>) {
        let fields = &classes.get(self.class.index()).expect("a class").fields;
        for (field, sub) in fields.iter().zip(&self.fields) {
            match sub {
                Some(sub) => sub.add_leaves(classes, reps),
                None if field.rep == Rep::None => {}
                None => reps.push(field.rep),
            }
        }
    }
}

impl FuncCode {
    /// A function with a frame of `frame`, whose first `params` variables
    /// of `vars` are its parameters, which only a call that names it runs.
    pub fn new(frame: bool, params: usize, vars: Vec<Var>, ret: Rep, body: Vec<Stmt>) -> FuncCode {
        FuncCode {
            role: Role::Plain,
            ordered: None,
            frame,
            params: u32::try_from(params).expect("fewer than 2^32 parameters"),
            vars,
            ret,
            spread: None,
            body,
        }
    }
}

impl Role {
    /// The type of function of a value with the code.
    pub fn ty(&self) -> Option<FuncTypeId> {
        match self {
            Role::Plain => None,
            Role::Value { ty, .. } | Role::Generator { ty, .. } => Some(*ty),
        }
    }

    /// The variables that a value with the code holds.
    pub fn captures(&self) -> &[Capture] {
        match self {
            Role::Plain => &[],
            Role::Value { captures, .. } | Role::Generator { captures, .. } => captures,
        }
    }
}

/// A variable that the code of a value captures from the function around
/// it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Capture {
    pub rep: Rep,
    /// `true` when the value holds the cell of the variable, and `false`
    /// when it holds the value of the variable.
    pub cell: bool,
}

/// What a new value of a function holds for a capture.
pub(crate) enum Captured {
    /// The value, for a capture without a cell.
    Value(Expr),
    /// The cell of a variable of the function that runs, or of the module.
    Cell(Place),
    /// The cell that the capture at the index of the code that runs holds.
    Outer(u32),
}

pub(crate) enum Stmt {
    /// An expression whose value the program drops.
    Expr(Expr),
    /// The value goes to each variable, from the first one. Each variable
    /// holds the values of the rep of the value, and gets the value in its
    /// own rep.
    Assign {
        targets: Vec<Place>,
        value: Expr,
    },
    /// The value of the global `from` goes to `to`, which holds the values
    /// of its rep, when `from` has one. Without it, `to` stays as it was.
    Copy {
        from: VarId,
        to: Place,
    },
    /// The values of `value`, a new tuple, in the form `form`, go to the
    /// variables of `targets`, after every field has its value. Each
    /// variable has the rep of its value.
    Spread {
        value: Expr,
        form: Spread,
        targets: Vec<Place>,
    },
    /// The `def` of the function, from which on a call finds it.
    Def(FuncId),
    /// The import of a name, from which on a read finds it.
    Import(ImportId),
    /// Adds a number to the count of the frames that the limit of the
    /// recursion tests.
    AddDepth(i32),
    /// The `class` statement, from which on a read finds the class.
    Class(ClassId),
    /// The value has the rep of the result of the function. A bare
    /// `return` and `return None` have no value.
    Return(Option<Expr>),
    /// Gives the uniform value as the next item of the generator whose body
    /// runs, and stops until the next call of the body. `saved` has the
    /// variables that keep their values, which [`crate::live`] finds.
    Yield {
        value: Expr,
        saved: Vec<VarId>,
    },
    /// Runs the arm of the exact class of `value`, and goes on after the
    /// switch when no arm has the class or the arm ends. `value` is a read.
    /// The switch reads it once to find the arm, and an arm reads the object
    /// again as an [`Expr::AsExact`] of `value`. A `value` of `Rep::Int` is
    /// the id of the class itself, as an object of `Type` holds it. When
    /// `complete` is `true`, the class of `value` is the class of an arm,
    /// and an id of no other arm runs the last arm.
    Switch {
        value: Expr,
        arms: Vec<(ClassId, Vec<Stmt>)>,
        complete: bool,
    },
    /// The condition is a `bool`.
    If {
        cond: Expr,
        then: Vec<Stmt>,
        else_: Vec<Stmt>,
    },
    /// The condition is a `bool`, and `else_` runs when the condition is
    /// false, not after a `break`.
    While {
        cond: Expr,
        body: Vec<Stmt>,
        else_: Vec<Stmt>,
    },
    /// `for` over `range(start, stop, step)` of three `int`s of 31 bits,
    /// which run once, in order. A counter of its own gives the variable
    /// each value, so an assignment to the variable in the body leaves the
    /// loop as it was, and the variable holds the values of an `int` in its
    /// own rep.
    /// A step of 0 raises `ValueError` at the site. `continue` goes to the
    /// next value, and `else_` runs when the loop ends without a `break`.
    ForRange {
        /// The loop for bounds outside 31 bits, when the program may have
        /// them.
        large: Option<Box<LargeRange>>,
        var: Place,
        start: Expr,
        stop: Expr,
        step: Expr,
        body: Vec<Stmt>,
        else_: Vec<Stmt>,
        site: Site,
    },
    Break,
    Continue,
    /// Code that the program never runs, as a call of a method on an
    /// object of a class that the program never makes.
    Unreachable,
    /// Runs an example of a docstring. What the body writes to the standard
    /// output goes to a buffer, and an exception of the body ends the body
    /// and nothing else, unless its class is [`Class::Limit`]. After the
    /// example, [`Expr::ExampleOutput`] gives what the body wrote, and
    /// [`Expr::ExampleException`] the exception.
    Example(Vec<Stmt>),
    /// Ends the program, with the exit code 0 when the `int` is 0, and 1
    /// otherwise.
    Exit(Expr),
    /// Sets the field at `field` of an object of `class` to the value,
    /// which has the rep of the field. The value runs before the object, as
    /// in CPython.
    SetField {
        object: Expr,
        class: ClassId,
        field: FieldId,
        value: Expr,
    },
    /// Takes the value of the field at `field` of an object of `class`, a
    /// field that may have no value, as `del` does.
    ClearField {
        object: Expr,
        class: ClassId,
        field: FieldId,
    },
    /// Sets the field at `field` of an object of `class` to the value, which
    /// reads the object again with [`Expr::Target`]. The object runs once,
    /// before the value, as in `t.x += v`.
    UpdateField {
        object: Expr,
        class: ClassId,
        field: FieldId,
        value: Expr,
    },
    /// Sets the code point at the index of a `str` that the prelude still
    /// builds. The index is in range.
    StrSet {
        builder: Expr,
        index: Expr,
        value: Expr,
    },
    /// Sets the link of `exception`, an object of a class that descends
    /// from the root of every exception, to the value.
    SetLink {
        exception: Expr,
        link: Link,
        value: Expr,
    },
    /// Sets what the traceback of `exception` adds after its text to
    /// `hint`, as [`Hinted::hint`] holds it.
    SetHint {
        exception: Expr,
        hint: Expr,
    },
    /// Raises `value`, an exception of `exceptions.py` of the prelude, at
    /// the site.
    Raise {
        value: Expr,
        site: Site,
    },
    /// Runs `body`, and `else_` when the body ends without an exception. An
    /// exception of the body ends it and runs `handler`, where
    /// [`Expr::Caught`] gives the exception. In a function with a frame,
    /// the frame goes to the traceback of the exception first, at the site
    /// where the body raised, as `PyTraceBack_Here` of CPython does, unless
    /// `frame` is `false`. The handler goes on after the `try` when it
    /// ends.
    Try {
        body: Vec<Stmt>,
        handler: Vec<Stmt>,
        else_: Vec<Stmt>,
        frame: bool,
    },
    /// Raises again the exception of the handler of the innermost
    /// [`Stmt::Try`] around the statement, with the frame of the code.
    Reraise,
    /// Raises again the exception that the innermost handler that runs
    /// handles, as a `raise` alone outside a handler does, without a new
    /// frame. Without one, it raises `missing` at the site.
    RaiseHandled {
        missing: Expr,
        site: Site,
    },
    /// Runs `body`, and takes the value of the variable at `place` at each
    /// exit of the body, as the name of an `except` loses its value in
    /// CPython. The exits are the end, a `break`, a `continue` or a
    /// `return` that leaves the body, and an exception, which goes on.
    UnbindAfter {
        place: Place,
        body: Vec<Stmt>,
    },
    /// Takes the value of the variable at `place`, as `del` does.
    Unbind(Place),
    /// Gives a new cell, without a value, to the variable of a
    /// comprehension.
    NewCell(Place),
    /// Runs `body` and then `cleanup`, as the `finally` of CPython. An
    /// exception of the body goes on after `cleanup`, which handles it as a
    /// handler does. An exception of the class `spython` of the limits goes
    /// on without `cleanup`, since it ends the program.
    Finally {
        body: Vec<Stmt>,
        cleanup: Vec<Stmt>,
    },
}

pub(crate) enum Expr {
    Str(String),
    /// An `int` that fits in 31 bits.
    Int(i32),
    Float(f64),
    Bool(bool),
    None,
    /// The `NotImplemented` that a special method of the prelude gives, a
    /// uniform value that no other value is.
    NotImplemented,
    /// A value of a rep that a value of `rep` also holds, as a `str` is a
    /// `str` or `None`.
    Widen {
        value: Box<Expr>,
        rep: Rep,
    },
    /// A value of a union that the checker narrows to `rep`, one of the
    /// types of the union.
    Narrow {
        value: Box<Expr>,
        rep: Rep,
    },
    /// Whether a value is `None`, as a `bool`.
    IsNone(Box<Expr>),
    /// Whether a value of a function is a bound method, of either kind, as
    /// a `bool`.
    IsBound(Box<Expr>),
    /// Whether a value of a function is a [`ValueKind::BuiltinMethod`], as
    /// a `bool`.
    IsBuiltinMethod(Box<Expr>),
    /// The object of a uniform value that is a bound method, as a uniform
    /// value.
    BoundObject(Box<Expr>),
    /// A uniform value, or the function that it calls when it is an
    /// adapter, as a uniform value.
    Unwrap(Box<Expr>),
    /// `value`, a uniform value, where a tuple of another class whose items
    /// convert to the ones of `class` is a tuple of `class`. The function
    /// `func` converts it, and stops the program at the site for a
    /// `NamedTuple`, whose class the program may see. Code that reads only
    /// the items has a call of another function in place of this node.
    SeenTuple {
        value: Box<Expr>,
        class: ClassId,
        func: FuncId,
        site: Site,
    },
    /// Whether the binding, flagged when it is a variable, has a value. The
    /// test of a global gives any number but 0 for `True`, so only a
    /// condition takes it.
    HasBinding(Binding),
    /// The place of the binding, an ordered global, among the ordered
    /// globals of its module, from 1, and 0 when it has no value.
    BindingPlace(Binding),
    /// The number of ordered globals of the module with a value.
    BoundGlobals(ModuleId),
    /// Whether two objects, each of a class, of a type of array or `None`,
    /// are the same object, as a `bool`.
    Is(Box<Expr>, Box<Expr>),
    /// The value of a variable. Only a read with a check may come before
    /// the first assignment.
    Load {
        place: Place,
        rep: Rep,
        check: Option<Check>,
    },
    /// A call with one argument for each parameter, of the same rep. The
    /// arguments come in the order of the call, and `order` has the
    /// argument of each parameter, or `None` when each parameter takes the
    /// argument in its place. Only a call with a check may come before
    /// the `def`.
    Call {
        func: FuncId,
        args: Vec<Expr>,
        order: Option<Vec<u32>>,
        rep: Rep,
        site: Site,
        check: Option<Check>,
    },
    /// A call of `callee`, a value of a type of function, with one argument
    /// for each parameter of the type, of the same rep, after `callee`
    /// runs. The call may raise at the site, as a call of a function that
    /// the compiler does not know, and raises `RecursionError` at `limit`.
    CallValue {
        callee: Box<Expr>,
        args: Vec<Expr>,
        rep: Rep,
        site: Site,
        limit: Site,
    },
    /// A `bool` read as an `int`, as an operand of an operator of `int`.
    BoolAsInt(Box<Expr>),
    /// An operator on two `int`s.
    Arith {
        op: ArithOp,
        left: Box<Expr>,
        right: Box<Expr>,
        site: Site,
    },
    /// An operator on two `int`s of the program, each a [`Rep::Integer`] or a
    /// [`Rep::Uniform`] that is a `bool` or an `int`, which gives a value of
    /// `rep`: a [`Rep::Integer`], or a [`Rep::Uniform`] when `op` may give a
    /// `bool` or a `float` for the types of the operands.
    IntegerArith {
        op: IntegerOp,
        /// The function of `big.py` for the operands or the result that do
        /// not fit in 31 bits, and for a `bool` or a member of an `IntEnum`.
        slow: FuncId,
        left: Box<Expr>,
        right: Box<Expr>,
        rep: Rep,
        site: Site,
    },
    /// `&`, `|` or `^` on two `int`s, or on two `bool`s when `rep` is
    /// [`Rep::Bool`]. The result of two values of 31 bits fits in 31 bits,
    /// so it raises nothing.
    Bits {
        op: BitOp,
        left: Box<Expr>,
        right: Box<Expr>,
        rep: Rep,
    },
    /// An `int` read as a `float`, as an operand of an operator of `float`.
    IntAsFloat(Box<Expr>),
    /// `+`, `-` or `*` on two `float`s, which raises nothing.
    FloatArith {
        op: FloatOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    /// `-` on a `float`, which gives `-0.0` for `0.0`.
    FloatNeg(Box<Expr>),
    /// A value of the type of function `ty`, whose code is `func`, a
    /// function with [`Role::Value`]. Without `captures`, the value is the
    /// one value of the function, the same at each read, as the value of a
    /// `def` is. With them, it is a new value, as a `lambda` makes.
    /// `defaults` holds the value of each default of the type, from the
    /// last parameter to the first.
    Closure {
        func: FuncId,
        ty: FuncTypeId,
        captures: Option<Vec<Captured>>,
        defaults: Vec<Expr>,
    },
    /// The default at `index` of `value`, a value of the type of function
    /// `ty`, of `rep`, where the default of the last parameter is at 0.
    FuncDefault {
        value: Box<Expr>,
        ty: FuncTypeId,
        index: u32,
        rep: Rep,
    },
    /// The variable at `index` among the captures of the code that runs, of
    /// `rep`. A read of a cell without a value raises the error of `check`.
    Capture {
        index: u32,
        rep: Rep,
        check: Option<Check>,
    },
    /// `int` of a `float`, which drops the fraction. The prelude tests before
    /// that the result fits in 31 bits.
    FloatAsInt(Box<Expr>),
    /// `abs` of a `float`, which gives `0.0` for `-0.0`.
    FloatAbs(Box<Expr>),
    /// A `float` rounded to the nearest whole value, with a tie going to
    /// the even one, as `round` does.
    FloatRound(Box<Expr>),
    /// The object that `value` gives, the one place where a value of an
    /// object may be null, because a call may assign `None` to a field
    /// after the test that narrows the field. A null raises `AttributeError`
    /// with `text` at the site, as an attribute of `None` does in CPython.
    NotNone {
        value: Box<Expr>,
        text: String,
        site: Site,
    },
    /// The value of `value`, a union, as a value of `rep`, the type that
    /// the checker gives to it. A value of another type is a limit with
    /// `text` at the site, as when a call assigns a field after the test
    /// that narrowed its type.
    Expect {
        value: Box<Expr>,
        rep: Rep,
        text: String,
        site: Site,
    },
    /// `link` of `exception`, an object of a class that descends from the
    /// root of every exception, which has `rep`.
    Link {
        exception: Box<Expr>,
        link: Link,
        rep: Rep,
    },
    /// The field at `field` of an object of `class`, which has `rep`.
    Field {
        object: Box<Expr>,
        class: ClassId,
        field: FieldId,
        rep: Rep,
    },
    /// Whether the field at `field` of an object of `class` has a value,
    /// for a field of [`UserClass::optional`].
    HasValue {
        object: Box<Expr>,
        class: ClassId,
        field: FieldId,
    },
    /// A new object of `class`, with a value of the rep of each field.
    New {
        class: ClassId,
        fields: Vec<Expr>,
    },
    /// A new object of `class`, a class with [`UserClass::unset`], whose
    /// fields get their values from the `__init__` of the class.
    Empty(ClassId),
    /// Whether an object is an object of `class` and of no class that
    /// descends from it, as a `bool`.
    IsExact {
        value: Box<Expr>,
        class: ClassId,
    },
    /// Whether `value` is an instance of a type, as a `bool`. `rep` is the
    /// rep of `value`, whose values are all of the type, one of the types of
    /// the union that `value` has, or `None` when no value of the rep of
    /// `value` is of the type. A test of an object finds no object in a
    /// null, and a test of an `int` finds a `bool` too. A read of the class
    /// before its `class` statement raises the error of `check`, after
    /// `value` runs.
    IsInstance {
        value: Box<Expr>,
        rep: Option<Rep>,
        check: Option<(Binding, Check)>,
    },
    /// An object of exactly `class`, as an [`Expr::IsExact`] or the arm of a
    /// [`Stmt::Switch`] finds, or as the caller knows, as a value of the
    /// class.
    AsExact {
        value: Box<Expr>,
        class: ClassId,
    },
    /// A new array of the type `array`, with a value of the rep of its
    /// items for each item, which the program evaluates in order.
    Array {
        array: ArrayId,
        items: Vec<Expr>,
    },
    /// Whether the `repr` of the object runs, as a `bool`.
    InRepr(Box<Expr>),
    /// `value`, which runs with `object` among the objects whose `repr`
    /// runs. An exception of `value` takes the object out too, as the
    /// `finally` of CPython does.
    DuringRepr {
        object: Box<Expr>,
        value: Box<Expr>,
    },
    /// The object at `member` among the members of `class`.
    Member {
        class: ClassId,
        member: u32,
    },
    /// The id of `class` as an `int`, or with `last` the id of the last
    /// class that descends from it. Only the emitter numbers the classes.
    ClassId {
        class: ClassId,
        last: bool,
    },
    /// `value`, once the name of `binding` has a value. A read of the name
    /// before raises the error of `check`, as a read of a name of an
    /// import before the import does.
    After {
        binding: Binding,
        check: Check,
        value: Box<Expr>,
    },
    /// A function of `math` of a `float`. A result that CPython rejects
    /// raises at the site.
    MathCall {
        func: MathFunc,
        operand: Box<Expr>,
        site: Site,
    },
    /// A function of `math` of two `float`s. A result that CPython rejects
    /// raises at the site.
    Math2Call {
        func: MathFunc2,
        x: Box<Expr>,
        y: Box<Expr>,
        site: Site,
    },
    /// `math.fma(x, y, z)` of three `float`s. A nan from values that are not
    /// nan, and an infinity from finite values, raise at the site. With
    /// [`Site::Never`], it is the `fma` of C, which raises nothing.
    Fma {
        x: Box<Expr>,
        y: Box<Expr>,
        z: Box<Expr>,
        site: Site,
    },
    /// A function of `math` of two `float`s that never raises, with `x`
    /// the first argument and `y` the second.
    Float2Call {
        func: FloatFunc2,
        x: Box<Expr>,
        y: Box<Expr>,
    },
    /// `math.ldexp(x, i)` of a `float` and an `int`. A result too large
    /// for a `float` raises `OverflowError` at the site.
    Ldexp {
        x: Box<Expr>,
        i: Box<Expr>,
        site: Site,
    },
    /// `a * b % m` of three `int`s, with an `m` that is not 0. The product
    /// does not leave 64 bits, and the rest fits in 31 bits.
    MulMod {
        a: Box<Expr>,
        b: Box<Expr>,
        m: Box<Expr>,
    },
    /// `math.isclose(a, b)` of two `float`s, as a `bool`, with the
    /// tolerances that the call gives in the order of the call. A negative
    /// tolerance raises `ValueError` at the site.
    IsClose {
        a: Box<Expr>,
        b: Box<Expr>,
        tolerances: Vec<(Tolerance, Expr)>,
        site: Site,
    },
    /// The square root of a `float`. A value below 0 raises `ValueError`
    /// at the site.
    FloatSqrt {
        operand: Box<Expr>,
        site: Site,
    },
    /// The greatest whole `float` not above the `float`, as `math.floor`.
    FloatFloor(Box<Expr>),
    /// The least whole `float` not below the `float`, as `math.ceil`.
    FloatCeil(Box<Expr>),
    /// `round` of a `float` to `digits` digits. A rounded value too large
    /// for a `float` raises `OverflowError` at the site.
    FloatRoundDigits {
        operand: Box<Expr>,
        digits: Box<Expr>,
        site: Site,
    },
    /// `/`, `//` or `%` on two `float`s. A divisor of 0 raises
    /// `ZeroDivisionError` at the site.
    Div {
        op: DivOp,
        left: Box<Expr>,
        right: Box<Expr>,
        site: Site,
    },
    /// `**` on two `float`s, which raises at the site the errors of CPython
    /// and the error of a result that would be a `complex`.
    FloatPow {
        left: Box<Expr>,
        right: Box<Expr>,
        site: Site,
    },
    /// Two `str`s, one after the other. The site is where the program runs
    /// out of memory for the result.
    Concat {
        left: Box<Expr>,
        right: Box<Expr>,
        site: Site,
    },
    /// The `str` of an `int`, a `float` or a `bool`. The site is where the
    /// program runs out of memory for the result.
    StrOf {
        operand: Box<Expr>,
        site: Site,
    },
    /// The `str`s of an f-string, one after the other. The program
    /// evaluates every part before it joins them, and the site is where it
    /// runs out of memory for the result.
    Join {
        parts: Vec<Expr>,
        site: Site,
    },
    /// A `str` repeated an `int` number of times, where either operand may
    /// come first. The result raises `MemoryError` at the site when it is
    /// too long.
    Repeat {
        left: Box<Expr>,
        right: Box<Expr>,
        site: Site,
    },
    /// The `repr` of a uniform value, as a `str`. The `repr` of an object
    /// may raise, at the site.
    UniformRepr {
        value: Box<Expr>,
        site: Site,
    },
    /// The `str` of a uniform value, as a `str`. The `str` of an object
    /// may raise, at the site.
    UniformStr {
        value: Box<Expr>,
        site: Site,
    },
    /// Whether two uniform values are equal, as a `bool`. Two objects of
    /// a class of `eqs` go to the function beside the class, which may
    /// raise at the site, and the rest compare as [`Expr::Compare`] does.
    UniformEq {
        left: Box<Expr>,
        right: Box<Expr>,
        eqs: Vec<(ClassId, FuncId)>,
        site: Site,
    },
    /// What the body of the last [`Stmt::Example`] wrote to the standard
    /// output, as a `str`.
    ExampleOutput,
    /// The last line of the traceback of the exception that ended the body
    /// of the last [`Stmt::Example`], with its `\n`, as a `str`. An example
    /// that raised nothing gives an empty `str`.
    ExampleException,
    /// The exception of the handler of the innermost [`Stmt::Try`] around
    /// the expression, an object of `class`, the root of every exception.
    Caught(ClassId),
    /// Writes a `str` to the standard error, and flushes it when the text
    /// has a `\n` or a `\r`, as `sys.stderr` does with its line buffering.
    WriteErr(Box<Expr>),
    /// Writes a value as `str` gives it, as one call of `write` of the
    /// standard output. The conversion of an object, and a write that
    /// fails, raise at the site.
    Write {
        value: Box<Expr>,
        site: Site,
    },
    /// Flushes the standard output. A flush that fails raises `OSError` at
    /// the site.
    Flush(Site),
    /// Stops the program at the site with the error of spython of a `str`,
    /// for what CPython does and spython cannot.
    Stop {
        text: Box<Expr>,
        site: Site,
    },
    /// A new `str` of `len` code points, each of them 0, which the prelude
    /// builds with [`Stmt::StrSet`]. The site is where the program runs out
    /// of memory for it.
    StrNew {
        len: Box<Expr>,
        site: Site,
    },
    /// The length of an array, as an `int`.
    ArrayLen(Box<Expr>),
    /// Writes the UTF-8 bytes of the arguments of the program, its path
    /// first, each of them followed by a 0, at the start of the free
    /// memory, and gives their number as an `int`.
    ArgsBytes,
    /// Writes the bytes that the standard input has up to its end at the
    /// start of the free memory, and gives their number as an `int`. A read
    /// that fails raises `OSError` at the site.
    ReadStdin(Site),
    /// The byte at the `int` offset in the free memory, as an `int`. It
    /// reads what [`Expr::ArgsBytes`] or [`Expr::ReadStdin`] wrote, before
    /// any other use of the free memory.
    MemoryByte(Box<Expr>),
    /// A new array of the type with an `int` number of items, each the
    /// default of its rep. The site is where the program runs out of
    /// memory for the array.
    ArrayNew {
        array: ArrayId,
        len: Box<Expr>,
        site: Site,
    },
    /// Sets `count` items of an array, from the `int` `start`, to the
    /// default of their rep, so the items that were there may go. Both are
    /// `int`s in range.
    ArrayClear {
        array: Box<Expr>,
        start: Box<Expr>,
        count: Box<Expr>,
    },
    /// The item of an array at an `int` index that is not negative and is
    /// below its length, which has `rep`, the rep of the items.
    Item {
        array: Box<Expr>,
        index: Box<Expr>,
        rep: Rep,
    },
    /// Sets the item at the `int` index of an array to the value, which has
    /// the rep of the items. The index is not negative and is below the
    /// length of the array.
    SetItem {
        array: Box<Expr>,
        index: Box<Expr>,
        value: Box<Expr>,
    },
    /// Copies `count` items of `src`, from the `int` `start`, to `dst`,
    /// from the `int` `at`, as if through a buffer, so the two ranges may
    /// overlap. `dst` and `src` are two arrays of the same type, and both
    /// ranges are in range.
    CopyItems {
        dst: Box<Expr>,
        at: Box<Expr>,
        src: Box<Expr>,
        start: Box<Expr>,
        count: Box<Expr>,
    },
    /// The code point of a `str` at an index in range, as an `int`.
    CodePoint {
        value: Box<Expr>,
        index: Box<Expr>,
    },
    /// The code point at an `int` index of the mapping `case` of a code
    /// point, as an `int`, or -1 when the mapping has fewer code points.
    CaseAt {
        case: Case,
        operand: Box<Expr>,
        index: Box<Expr>,
    },
    /// The value of a code point as a decimal digit, as an `int`, or -1
    /// when the code point is not a decimal digit.
    DecimalValue(Box<Expr>),
    /// The `float` of a `str` of ASCII in the form of a `float` of Python
    /// without underscores.
    ParseFloat(Box<Expr>),
    /// The digits of `|value|`, a finite `float`, as a `str`, which the
    /// builtin `f64_digits` gives for `mode` and `n`, two `int`s.
    FloatDigits {
        value: Box<Expr>,
        mode: Box<Expr>,
        n: Box<Expr>,
    },
    /// The value, a `str`, or a copy of it when it is a member of a
    /// `StrEnum`, whose identity is the member.
    Plain(Box<Expr>),
    /// Whether the value, a `str`, is a member of a `StrEnum`.
    IsOwnStr(Box<Expr>),
    /// The id of the class of the value, an object, or -1 for a value that
    /// is no object, which no class has.
    ClassIdOf(Box<Expr>),
    /// The identity of an object, a number from 1 that the object takes at
    /// the first request, in the order of the requests. The request that
    /// would give a number outside 31 bits stops the program at the site.
    Identity {
        object: Box<Expr>,
        site: Site,
    },
    /// The `hash` of the value, as CPython gives it.
    Hash(Box<Expr>),
    /// An `I64` or an `I32` as an `int`. A value outside 31 bits stops the
    /// program at the site.
    MachineInt {
        value: Box<Expr>,
        site: Site,
    },
    /// A value of `rep` that no read sees, as the item that `next` of an
    /// iterator of the prelude gives past the last one. A `str` is `""`, a
    /// number or a `bool` is 0, and a value whose type in the wasm takes
    /// null is null.
    Unset(Rep),
    /// `op` on two machine integers of the same type, as the instruction
    /// of WASM gives it.
    Machine {
        op: MachineOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    /// `op` on `operand`, which has the rep that `op` takes.
    MachineUnary {
        op: MachineUnaryOp,
        operand: Box<Expr>,
    },
    /// A machine integer of type `rep` with the bits of `value`.
    MachineConst {
        value: i64,
        rep: Rep,
    },
    /// An `int` as a machine integer of type `rep`.
    MachineOfInt {
        value: Box<Expr>,
        rep: Rep,
    },
    /// Whether a code point is in `set`, as a `bool`.
    CodePointIs {
        set: CodePointSet,
        operand: Box<Expr>,
    },
    /// The code point of a `str` at an `int` index, as a `str`. An index
    /// out of range raises `IndexError` at the site.
    Index {
        value: Box<Expr>,
        index: Box<Expr>,
        site: Site,
    },
    /// The code points of a `str` from the `int` `start` up to the `int`
    /// `stop`, as a `str`. The slice goes from the first code point without
    /// a `start`, and to the last one without a `stop`. The site is where
    /// the program runs out of memory for the result.
    Slice {
        value: Box<Expr>,
        start: Option<Box<Expr>>,
        stop: Option<Box<Expr>>,
        site: Site,
    },
    /// `len` of a `str`. A length outside 31 bits stops the program at the
    /// site.
    Len {
        operand: Box<Expr>,
        site: Site,
    },
    /// The truth of an `int`, a `float`, a `str` or an object, as a `bool`.
    /// A number is true when it is not 0, and a `str` when it is not empty.
    /// `nan` is true, and `-0.0` is false. An object is true, and `None` is
    /// false.
    Truth(Box<Expr>),
    /// `not` on a `bool`, which may be the truth of another value.
    Not(Box<Expr>),
    /// `and` or `or`, which gives the left value or the right one. `left`
    /// runs first, and then `test`, the truth of the left value as a
    /// `bool`, which reads the left value with [`Expr::LogicLeft`]. When
    /// the test decides the result, `value` gives it from the left value,
    /// and otherwise `right` runs and gives it. `value` and `right` have
    /// the rep of the result.
    Logic {
        op: LogicOp,
        left: Box<Expr>,
        test: Box<Expr>,
        value: Box<Expr>,
        right: Box<Expr>,
    },
    /// The left value of the [`Expr::Logic`] that encloses the expression,
    /// a value of `rep`.
    LogicLeft(Rep),
    /// The statements of `stmts` and then `value`, as the loop in line of
    /// a comprehension.
    Block {
        stmts: Vec<Stmt>,
        value: Box<Expr>,
    },
    /// `then if cond else else_`, with `then` and `else_` of the same rep.
    /// Only the value that `cond` picks runs.
    IfElse {
        cond: Box<Expr>,
        then: Box<Expr>,
        else_: Box<Expr>,
    },
    /// A chain of comparisons of `int`s, of `float`s or of `str`s, as in
    /// `a < b <= c`.
    /// Each operand after the first comes with the operator on its left.
    Compare(Box<Expr>, Vec<(CmpOp, Expr)>),
    /// `min` or `max` of two or more values of the same rep. As in CPython,
    /// a value replaces the result only when it is less, for `min`, or
    /// greater, for `max`, so `max(nan, 1.0)` is `nan` and `max(-0.0, 0.0)`
    /// is `-0.0`.
    MinMax {
        op: MinMaxOp,
        first: Box<Expr>,
        rest: Vec<Expr>,
    },
    /// The object of the [`Stmt::UpdateField`] that encloses the expression.
    Target(ClassId),
    /// The generator whose body runs, an object of the class.
    Generator(ClassId),
    /// A chain of comparisons, as `a < b < c`. Each link runs its operand
    /// and then its test, a `bool` that reads the value before the operand
    /// with [`Expr::ChainLeft`] and the operand with [`Expr::ChainRight`].
    /// A test that is false ends the chain with `False`, before the
    /// operand of the next link runs.
    Chain {
        first: Box<Expr>,
        links: Vec<(Expr, Expr)>,
    },
    /// The value on the left of the test of the [`Expr::Chain`] that
    /// encloses the expression, a value of `rep`.
    ChainLeft(Rep),
    /// The value on the right of the test of the [`Expr::Chain`] that
    /// encloses the expression, a value of `rep`.
    ChainRight(Rep),
}

/// What a read or a call raises at the site when the name has no value.
pub(crate) struct Check {
    pub site: Site,
    pub error: Undefined,
}

pub(crate) enum Undefined {
    /// The text of the `UnboundLocalError`.
    Local(String),
    Hinted(Box<Hinted>),
}

/// An exception whose traceback suggests a name that has a value when the
/// program writes the traceback, as CPython does.
pub(crate) struct Hinted {
    pub class: Class,
    /// The text of the error, a `str`. No [`Visit`] goes to it.
    pub text: Expr,
    /// What the traceback adds after the text, a `str` or a function
    /// without parameters that gives it, and `None` when it adds nothing.
    /// No [`Visit`] goes to it.
    pub hint: Option<Expr>,
}

/// A name that may have a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Binding {
    Local(VarId),
    Global(VarId),
    Func(FuncId),
    Import(ImportId),
    Class(ClassId),
    /// The capture at the index of the code that runs.
    Capture(u32),
}

/// A function of `math` of one `float` that has a builtin of the same name
/// and raises as `math_1` of CPython does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum MathFunc {
    Exp,
    Exp2,
    Expm1,
    Log,
    Log2,
    Log10,
    Log1p,
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Sinh,
    Cosh,
    Tanh,
    Asinh,
    Acosh,
    Atanh,
    Cbrt,
    Erf,
    Erfc,
    Gamma,
    Lgamma,
    Ulp,
}

impl MathFunc {
    /// Each function, with its name in `math` and its builtin.
    pub const NAMES: [(MathFunc, &'static str, &'static str); 25] = [
        (MathFunc::Exp, "exp", "f64_exp"),
        (MathFunc::Exp2, "exp2", "f64_exp2"),
        (MathFunc::Expm1, "expm1", "f64_expm1"),
        (MathFunc::Log, "log", "f64_log"),
        (MathFunc::Log2, "log2", "f64_log2"),
        (MathFunc::Log10, "log10", "f64_log10"),
        (MathFunc::Log1p, "log1p", "f64_log1p"),
        (MathFunc::Sin, "sin", "f64_sin"),
        (MathFunc::Cos, "cos", "f64_cos"),
        (MathFunc::Tan, "tan", "f64_tan"),
        (MathFunc::Asin, "asin", "f64_asin"),
        (MathFunc::Acos, "acos", "f64_acos"),
        (MathFunc::Atan, "atan", "f64_atan"),
        (MathFunc::Sinh, "sinh", "f64_sinh"),
        (MathFunc::Cosh, "cosh", "f64_cosh"),
        (MathFunc::Tanh, "tanh", "f64_tanh"),
        (MathFunc::Asinh, "asinh", "f64_asinh"),
        (MathFunc::Acosh, "acosh", "f64_acosh"),
        (MathFunc::Atanh, "atanh", "f64_atanh"),
        (MathFunc::Cbrt, "cbrt", "f64_cbrt"),
        (MathFunc::Erf, "erf", "f64_erf"),
        (MathFunc::Erfc, "erfc", "f64_erfc"),
        (MathFunc::Gamma, "gamma", "f64_gamma"),
        (MathFunc::Lgamma, "lgamma", "f64_lgamma"),
        (MathFunc::Ulp, "ulp", "f64_ulp"),
    ];

    /// The function that `math` names `name`.
    pub fn of(name: &str) -> Option<MathFunc> {
        (Self::NAMES.iter())
            .find(|(_, n, _)| *n == name)
            .map(|(func, ..)| *func)
    }

    pub fn builtin(self) -> &'static str {
        (Self::NAMES.iter())
            .find(|(func, ..)| *func == self)
            .map(|(.., builtin)| *builtin)
            .expect("a builtin for each function")
    }

    /// Returns `true` if an infinite result of a finite value raises
    /// `OverflowError`, `false` when it raises `ValueError`, as in CPython.
    pub fn can_overflow(self) -> bool {
        matches!(
            self,
            MathFunc::Exp
                | MathFunc::Exp2
                | MathFunc::Expm1
                | MathFunc::Sinh
                | MathFunc::Cosh
                | MathFunc::Gamma
                | MathFunc::Lgamma
        )
    }
}

/// A function of `math` of two `float`s that has a builtin and raises as
/// `math_2` of CPython does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum MathFunc2 {
    Fmod,
    Remainder,
    Pow,
}

impl MathFunc2 {
    /// Each function, with its name in `math` and its builtin.
    pub const NAMES: [(MathFunc2, &'static str, &'static str); 3] = [
        (MathFunc2::Fmod, "fmod", "f64_fmod"),
        (MathFunc2::Remainder, "remainder", "f64_remainder"),
        (MathFunc2::Pow, "pow", "f64_math_pow"),
    ];

    /// The function that `math` names `name`.
    pub fn of(name: &str) -> Option<MathFunc2> {
        (Self::NAMES.iter())
            .find(|(_, n, _)| *n == name)
            .map(|(func, ..)| *func)
    }

    pub fn builtin(self) -> &'static str {
        (Self::NAMES.iter())
            .find(|(func, ..)| *func == self)
            .map(|(.., builtin)| *builtin)
            .expect("a builtin for each function")
    }

    /// Returns `true` if two finite values may give an infinity, `false`
    /// otherwise.
    pub fn can_overflow(self) -> bool {
        match self {
            MathFunc2::Fmod | MathFunc2::Remainder => false,
            MathFunc2::Pow => true,
        }
    }
}

/// A function of `math` of two `float`s that never raises.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FloatFunc2 {
    Atan2,
    Nextafter,
    Copysign,
}

impl FloatFunc2 {
    /// Each function, with its name in `math` and its builtin, which is
    /// `None` for the one that is an instruction.
    pub const NAMES: [(FloatFunc2, &'static str, Option<&'static str>); 3] = [
        (FloatFunc2::Atan2, "atan2", Some("f64_atan2")),
        (FloatFunc2::Nextafter, "nextafter", Some("f64_nextafter")),
        (FloatFunc2::Copysign, "copysign", None),
    ];

    /// The function that `math` names `name`.
    pub fn of(name: &str) -> Option<FloatFunc2> {
        (Self::NAMES.iter())
            .find(|(_, n, _)| *n == name)
            .map(|(func, ..)| *func)
    }

    /// The builtin of the function, and `None` for the one that is an
    /// instruction.
    pub fn builtin(self) -> Option<&'static str> {
        (Self::NAMES.iter())
            .find(|(func, ..)| *func == self)
            .and_then(|(.., builtin)| *builtin)
    }
}

/// A tolerance of `math.isclose`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tolerance {
    /// `rel_tol`, `1e-09` by default.
    Rel,
    /// `abs_tol`, `0.0` by default.
    Abs,
}

/// A set of code points of Unicode, which a builtin tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CodePointSet {
    /// The code points that `str.isprintable` accepts.
    Printable,
    /// The code points with the property `Cased`.
    Cased,
    /// The code points with the property `Case_Ignorable`.
    CaseIgnorable,
    /// The code points with the property `Uppercase`.
    Uppercase,
    /// The code points with the property `Lowercase`.
    Lowercase,
    /// The code points that `str.isalpha` accepts.
    Alpha,
    /// The code points that `str.isdecimal` accepts.
    Decimal,
    /// The code points that `str.isdigit` accepts.
    Digit,
    /// The code points that `str.isnumeric` accepts.
    Numeric,
    /// The code points with the property `XID_Start`.
    XidStart,
    /// The code points with the property `XID_Continue`.
    XidContinue,
}

impl CodePointSet {
    /// Each set, with its function in the stub of the intrinsics and its
    /// builtin.
    pub const NAMES: [(CodePointSet, &str, &str); 11] = [
        (CodePointSet::Printable, "is_printable", "str_is_printable"),
        (CodePointSet::Cased, "is_cased", "str_is_cased"),
        (
            CodePointSet::CaseIgnorable,
            "is_case_ignorable",
            "str_is_case_ignorable",
        ),
        (CodePointSet::Uppercase, "is_uppercase", "str_is_uppercase"),
        (CodePointSet::Lowercase, "is_lowercase", "str_is_lowercase"),
        (CodePointSet::Alpha, "is_alpha", "str_is_alpha"),
        (CodePointSet::Decimal, "is_decimal", "str_is_decimal"),
        (CodePointSet::Digit, "is_digit", "str_is_digit"),
        (CodePointSet::Numeric, "is_numeric", "str_is_numeric"),
        (CodePointSet::XidStart, "is_xid_start", "str_is_xid_start"),
        (
            CodePointSet::XidContinue,
            "is_xid_continue",
            "str_is_xid_continue",
        ),
    ];

    /// The set that the function `name` of the stub of the intrinsics tests.
    pub fn of(name: &str) -> Option<Self> {
        Self::NAMES
            .iter()
            .find(|(_, stub, _)| *stub == name)
            .map(|(set, ..)| *set)
    }

    pub fn builtin(self) -> &'static str {
        Self::NAMES
            .iter()
            .find(|(set, ..)| *set == self)
            .map(|(.., builtin)| *builtin)
            .expect("a builtin for each set")
    }
}

/// A mapping of the case of a code point to code points, as Unicode
/// gives it with the special casings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Case {
    Upper,
    Lower,
    Title,
    Fold,
}

impl Case {
    /// Each mapping, with its function in the stub of the intrinsics and
    /// its builtin.
    pub const NAMES: [(Case, &str, &str); 4] = [
        (Case::Upper, "upper_at", "str_upper_at"),
        (Case::Lower, "lower_at", "str_lower_at"),
        (Case::Title, "title_at", "str_title_at"),
        (Case::Fold, "fold_at", "str_fold_at"),
    ];

    /// The mapping that the function `name` of the stub of the intrinsics
    /// gives.
    pub fn of(name: &str) -> Option<Self> {
        Self::NAMES
            .iter()
            .find(|(_, stub, _)| *stub == name)
            .map(|(case, ..)| *case)
    }

    pub fn builtin(self) -> &'static str {
        Self::NAMES
            .iter()
            .find(|(case, ..)| *case == self)
            .map(|(.., builtin)| *builtin)
            .expect("a builtin for each mapping")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ArithOp {
    Add,
    Sub,
    Mul,
    FloorDiv,
    Mod,
    LShift,
    RShift,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum BitOp {
    And,
    Or,
    Xor,
}

/// An operator on two `int`s of the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum IntegerOp {
    Arith(ArithOp),
    /// It gives a `bool` for two `bool`s.
    Bits(BitOp),
    /// It gives a `float` for a negative exponent.
    Pow,
}

/// An operation of a machine integer, with the instruction of WASM that
/// has its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MachineOp {
    Add,
    Sub,
    Mul,
    DivS,
    DivU,
    RemS,
    RemU,
    And,
    Or,
    Xor,
    Shl,
    ShrS,
    ShrU,
    Rotl,
    Eq,
    Ne,
    LtS,
    LtU,
}

/// An instruction of WASM on one machine integer, or that gives one of a
/// `float`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MachineUnaryOp {
    /// The number of the high bits of an `I64` that are 0, as an `I64`.
    Clz,
    /// The low bits of an `I64`, as an `I32`.
    Wrap,
    /// An `I32` without a sign as an `I64`.
    ExtendU,
    /// The `float` nearest to an `I64`, a tie to the even.
    ToFloatS,
    /// The same for an `I64` without a sign.
    ToFloatU,
    /// A `float` without its fraction, as an `I64`.
    TruncS,
}

impl MachineUnaryOp {
    /// The rep of the operand and the one of the result.
    pub(crate) fn reps(self) -> (Rep, Rep) {
        match self {
            Self::Clz => (Rep::I64, Rep::I64),
            Self::Wrap => (Rep::I64, Rep::I32),
            Self::ExtendU => (Rep::I32, Rep::I64),
            Self::ToFloatS | Self::ToFloatU => (Rep::I64, Rep::Float),
            Self::TruncS => (Rep::Float, Rep::I64),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FloatOp {
    Add,
    Sub,
    Mul,
}

/// An operator of `float` that divides, which decides the message of the
/// `ZeroDivisionError`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum DivOp {
    /// `/`, where `ints` is `true` when both operands were `int`s or
    /// `bool`s.
    True {
        ints: bool,
    },
    Floor,
    Mod,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MinMaxOp {
    Min,
    Max,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LogicOp {
    And,
    Or,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum CmpOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

/// The shape of a value, which knows nothing of wasm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Rep {
    /// An `int` that fits in 31 bits, as every `int` of the prelude does.
    Int,
    /// An `int` of the program of any size, as a small `int` in a box or an
    /// object of `BigInt`. It is never a `bool` nor a member of an
    /// `IntEnum`.
    Integer,
    Float,
    Bool,
    Str,
    None,
    /// A `str` or `None`.
    StrOrNone,
    /// A value of any of the other reps, as a union of types holds.
    Uniform,
    /// An object of the class. A value of the rep is never null, but the
    /// operand of an [`Expr::NotNone`] may be, for the `None` that a call
    /// put in the place of the object after the test of its type.
    Object(ClassId),
    /// An object of the class or `None`.
    ObjectOrNone(ClassId),
    /// An array of the items of the type, which only the prelude holds.
    Array(ArrayId),
    /// An integer of 64 bits, which only the prelude holds.
    I64,
    /// An integer of 32 bits, which only the prelude holds.
    I32,
    /// A value of the type of function.
    Func(FuncTypeId),
}

/// The most digits of a [`BigLiteral`], which one instruction takes. It is
/// a limit of V8.
pub(crate) const BIG_LITERAL_MAX: usize = 10000;

/// An `int` that does not fit in 31 bits, as an object of `class`, the
/// class `BigInt` of the prelude.
#[derive(Clone, PartialEq)]
pub(crate) struct BigLiteral {
    pub class: ClassId,
    /// The type of the digits.
    pub array: ArrayId,
    pub negative: bool,
    /// As the class has them, at most [`BIG_LITERAL_MAX`].
    pub digits: Vec<i32>,
}

/// A literal that a field of a member of an `Enum` holds.
#[derive(Clone, PartialEq)]
pub(crate) enum Literal {
    /// An `int` of the program that fits in 31 bits.
    Int(i32),
    BigInt(BigLiteral),
    Float(f64),
    Bool(bool),
    Str(String),
    /// A `str` of its own with this text, distinct from every other `str`.
    /// It is the identity of a member of a `StrEnum`.
    Own(String),
    /// A tuple of `class` with these items.
    Tuple(ClassId, Vec<Literal>),
    /// A `float` or a `bool` as a uniform value. An `int` of the program and a
    /// `str` have the form of one.
    Boxed(Number),
    /// A value of the rep that no read sees, as a field that the
    /// `__init__` of an `Enum` assigns has before the call.
    Unset(Rep),
    /// The id of `class` as an `int`, or with `last` the id of the last
    /// class that descends from it. Only the emitter numbers the classes.
    ClassId {
        class: ClassId,
        last: bool,
    },
}

/// A number of [`Literal::Boxed`].
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Number {
    Float(f64),
    Bool(bool),
}

impl Number {
    pub(crate) fn rep(self) -> Rep {
        match self {
            Number::Float(_) => Rep::Float,
            Number::Bool(_) => Rep::Bool,
        }
    }

    /// The number as a value of its own rep.
    pub(crate) fn literal(self) -> Literal {
        match self {
            Number::Float(x) => Literal::Float(x),
            Number::Bool(b) => Literal::Bool(b),
        }
    }
}

impl Literal {
    pub(crate) fn rep(&self) -> Rep {
        match self {
            Literal::Int(_) | Literal::BigInt(_) => Rep::Integer,
            Literal::ClassId { .. } => Rep::Int,
            Literal::Float(_) => Rep::Float,
            Literal::Bool(_) => Rep::Bool,
            Literal::Str(_) | Literal::Own(_) => Rep::Str,
            Literal::Tuple(class, _) => Rep::Object(*class),
            Literal::Boxed(_) => Rep::Uniform,
            Literal::Unset(rep) => *rep,
        }
    }
}

impl Rep {
    /// Returns `true` if the rep is a machine integer of the prelude,
    /// `false` otherwise.
    pub fn is_machine(self) -> bool {
        self.machine_bits().is_some()
    }

    /// The width of a machine integer of the rep, in bits, and `None` for
    /// a rep of another type.
    pub fn machine_bits(self) -> Option<u32> {
        match self {
            Rep::I64 => Some(64),
            Rep::I32 => Some(32),
            _ => None,
        }
    }

    /// The class of an object of `self`, which may be `None` too, and
    /// `None` for a rep of another type.
    pub(crate) fn class(self) -> Option<ClassId> {
        match self {
            Rep::Object(class) | Rep::ObjectOrNone(class) => Some(class),
            _ => None,
        }
    }

    /// The type of function of `self`, and `None` for a rep of another
    /// type.
    pub(crate) fn func(self) -> Option<FuncTypeId> {
        match self {
            Rep::Func(ty) => Some(ty),
            _ => None,
        }
    }

    /// The type of the items of an array of `self`, and `None` for a rep of
    /// another type.
    pub(crate) fn array(self) -> Option<ArrayId> {
        match self {
            Rep::Array(array) => Some(array),
            _ => None,
        }
    }
}

impl Expr {
    /// The member at `member` of `class`, an `Enum`.
    pub fn member(class: ClassId, member: usize) -> Expr {
        Expr::Member {
            class,
            member: u32::try_from(member).expect("fewer than 2^32 members"),
        }
    }

    /// The expression that gives the value of this one, after the
    /// statements of a block and the test of a binding.
    pub fn result_mut(&mut self) -> &mut Expr {
        match self {
            Expr::After { value, .. } | Expr::Block { value, .. } => value.result_mut(),
            _ => self,
        }
    }

    /// The comparison of two values, as a `bool`.
    pub fn compare(left: Expr, op: CmpOp, right: Expr) -> Expr {
        Expr::Compare(Box::new(left), vec![(op, right)])
    }

    /// `value` after `stmts`, which is `value` alone when there is no
    /// statement.
    pub fn block(stmts: Vec<Stmt>, value: Expr) -> Expr {
        if stmts.is_empty() {
            return value;
        }
        Expr::Block {
            stmts,
            value: Box::new(value),
        }
    }

    /// `value`, which runs after the check of the binding, if there is one.
    pub fn checked(check: Option<(Binding, Check)>, value: Expr) -> Expr {
        match check {
            Some((binding, check)) => Expr::After {
                binding,
                check,
                value: Box::new(value),
            },
            None => value,
        }
    }

    /// `left op right` on two `bool`s.
    pub fn logic(op: LogicOp, left: Expr, right: Expr) -> Expr {
        Expr::Logic {
            op,
            left: Box::new(left),
            test: Box::new(Expr::LogicLeft(Rep::Bool)),
            value: Box::new(Expr::LogicLeft(Rep::Bool)),
            right: Box::new(right),
        }
    }

    /// `value`, after `first` runs and its value goes away.
    pub fn after(first: Expr, value: Expr) -> Expr {
        Expr::Block {
            stmts: vec![Stmt::Expr(first)],
            value: Box::new(value),
        }
    }

    pub fn rep(&self) -> Rep {
        match self {
            Expr::Unset(rep) => *rep,
            Expr::Str(_)
            | Expr::Concat { .. }
            | Expr::StrOf { .. }
            | Expr::Join { .. }
            | Expr::Repeat { .. }
            | Expr::StrNew { .. }
            | Expr::Slice { .. }
            | Expr::Plain(_)
            | Expr::UniformRepr { .. }
            | Expr::UniformStr { .. }
            | Expr::ExampleOutput
            | Expr::ExampleException
            | Expr::Index { .. }
            | Expr::FloatDigits { .. } => Rep::Str,
            Expr::Int(_)
            | Expr::BindingPlace(_)
            | Expr::BoundGlobals(_)
            | Expr::ClassId { .. }
            | Expr::ClassIdOf(_)
            | Expr::Identity { .. }
            | Expr::BoolAsInt(_)
            | Expr::Arith { .. }
            | Expr::MulMod { .. }
            | Expr::FloatAsInt(_)
            | Expr::CodePoint { .. }
            | Expr::CaseAt { .. }
            | Expr::DecimalValue(_)
            | Expr::MachineInt { .. }
            | Expr::ArrayLen(_)
            | Expr::ArgsBytes
            | Expr::ReadStdin(_)
            | Expr::MemoryByte(_)
            | Expr::Len { .. } => Rep::Int,
            Expr::Float(_)
            | Expr::IntAsFloat(_)
            | Expr::FloatArith { .. }
            | Expr::FloatNeg(_)
            | Expr::FloatAbs(_)
            | Expr::FloatRound(_)
            | Expr::FloatFloor(_)
            | Expr::FloatSqrt { .. }
            | Expr::MathCall { .. }
            | Expr::Float2Call { .. }
            | Expr::Math2Call { .. }
            | Expr::Fma { .. }
            | Expr::Ldexp { .. }
            | Expr::FloatCeil(_)
            | Expr::FloatRoundDigits { .. }
            | Expr::Div { .. }
            | Expr::FloatPow { .. }
            | Expr::ParseFloat(_) => Rep::Float,
            Expr::Hash(_) => Rep::I64,
            Expr::MachineConst { rep, .. } | Expr::MachineOfInt { rep, .. } => *rep,
            Expr::MachineUnary { op, .. } => op.reps().1,
            Expr::Machine { op, left, .. } => match op {
                MachineOp::Eq | MachineOp::Ne | MachineOp::LtS | MachineOp::LtU => Rep::Bool,
                MachineOp::Add
                | MachineOp::Sub
                | MachineOp::Mul
                | MachineOp::DivS
                | MachineOp::DivU
                | MachineOp::RemS
                | MachineOp::RemU
                | MachineOp::And
                | MachineOp::Or
                | MachineOp::Xor
                | MachineOp::Shl
                | MachineOp::ShrS
                | MachineOp::ShrU
                | MachineOp::Rotl => left.rep(),
            },
            Expr::Bool(_)
            | Expr::IsNone(_)
            | Expr::IsBound(_)
            | Expr::IsBuiltinMethod(_)
            | Expr::HasBinding(_)
            | Expr::Is(..)
            | Expr::IsExact { .. }
            | Expr::HasValue { .. }
            | Expr::IsInstance { .. }
            | Expr::CodePointIs { .. }
            | Expr::IsClose { .. }
            | Expr::Truth(_)
            | Expr::Not(_)
            | Expr::Compare(..)
            | Expr::Chain { .. }
            | Expr::UniformEq { .. }
            | Expr::InRepr(_)
            | Expr::IsOwnStr(_) => Rep::Bool,
            Expr::None => Rep::None,
            Expr::NotImplemented
            | Expr::BoundObject(_)
            | Expr::Unwrap(_)
            | Expr::SeenTuple { .. } => Rep::Uniform,
            Expr::Load { rep, .. }
            | Expr::Call { rep, .. }
            | Expr::CallValue { rep, .. }
            | Expr::Capture { rep, .. }
            | Expr::FuncDefault { rep, .. }
            | Expr::Widen { rep, .. }
            | Expr::Narrow { rep, .. }
            | Expr::Expect { rep, .. }
            | Expr::Item { rep, .. }
            | Expr::Field { rep, .. }
            | Expr::Link { rep, .. }
            | Expr::Bits { rep, .. } => *rep,
            Expr::Member { class, .. }
            | Expr::New { class, .. }
            | Expr::Empty(class)
            | Expr::Caught(class)
            | Expr::AsExact { class, .. }
            | Expr::Target(class)
            | Expr::Generator(class) => Rep::Object(*class),
            Expr::Array { array, .. } | Expr::ArrayNew { array, .. } => Rep::Array(*array),
            Expr::Closure { ty, .. } => Rep::Func(*ty),
            Expr::IntegerArith { rep, .. } => *rep,
            Expr::ChainLeft(rep) | Expr::ChainRight(rep) | Expr::LogicLeft(rep) => *rep,
            Expr::Logic { value, .. } => value.rep(),
            Expr::IfElse { then, .. } => then.rep(),
            Expr::Block { value, .. } => value.rep(),
            Expr::After { value, .. }
            | Expr::DuringRepr { value, .. }
            | Expr::NotNone { value, .. } => value.rep(),
            Expr::MinMax { first, .. } => first.rep(),
            Expr::WriteErr(_)
            | Expr::Write { .. }
            | Expr::Flush(_)
            | Expr::Stop { .. }
            | Expr::ArrayClear { .. }
            | Expr::SetItem { .. }
            | Expr::CopyItems { .. } => Rep::None,
        }
    }
}

/// A pass over the IR. [`Stmt::walk`] and [`Expr::walk`] take it to each
/// statement, each expression and each variable right inside one. The
/// default of the methods of a statement and of an expression goes on
/// inside.
///
/// The test of a [`Binding`] reads only the flag of its variable, and no
/// method gets it, so a pass that drops or moves variables leaves out the
/// ones with [`Var::flagged`].
pub(crate) trait Visit {
    /// A read of the variable of `place`, or a capture of its cell.
    fn read(&mut self, _place: Place) {}

    /// A change of the variable of `place`, which gets a value or a cell,
    /// or loses its value.
    fn write(&mut self, _place: Place) {}

    fn stmt(&mut self, stmt: &mut Stmt) {
        stmt.walk(self);
    }

    fn expr(&mut self, expr: &mut Expr) {
        expr.walk(self);
    }

    fn body(&mut self, body: &mut [Stmt]) {
        for stmt in body {
            self.stmt(stmt);
        }
    }
}

/// What a [`Stmt::ForRange`] does when a bound does not fit in 31 bits. The
/// body is the same.
pub(crate) struct LargeRange {
    /// A `bool` that tells, at each turn, if the loop is of this kind. The
    /// bounds of the loop do not run when it is `true`.
    pub cond: Expr,
    /// Gives the variable the next item, as a `bool` that is `false` past
    /// the last one.
    pub next: Expr,
}

impl LargeRange {
    fn exprs(&mut self) -> [&mut Expr; 2] {
        [&mut self.cond, &mut self.next]
    }
}

impl Stmt {
    /// The bodies right inside `self`, in the order of the code, without
    /// the ones of its expressions. The lowering gives a `del` as a block,
    /// whose statements count as a body.
    pub fn bodies(&self) -> Vec<&[Stmt]> {
        match self {
            Stmt::UnbindAfter { body, .. }
            | Stmt::Example(body)
            | Stmt::Expr(Expr::Block { stmts: body, .. }) => vec![body],
            Stmt::Try {
                body,
                handler,
                else_,
                ..
            } => vec![body, handler, else_],
            Stmt::Finally { body, cleanup } => vec![body, cleanup],
            Stmt::If { then, else_, .. }
            | Stmt::While {
                body: then, else_, ..
            }
            | Stmt::ForRange {
                body: then, else_, ..
            } => vec![then, else_],
            Stmt::Switch { arms, .. } => arms.iter().map(|(_, arm)| &arm[..]).collect(),
            Stmt::Expr(_)
            | Stmt::Yield { .. }
            | Stmt::Exit(_)
            | Stmt::Assign { .. }
            | Stmt::Spread { .. }
            | Stmt::Copy { .. }
            | Stmt::Return(_)
            | Stmt::SetField { .. }
            | Stmt::UpdateField { .. }
            | Stmt::ClearField { .. }
            | Stmt::StrSet { .. }
            | Stmt::SetLink { .. }
            | Stmt::SetHint { .. }
            | Stmt::Raise { .. }
            | Stmt::RaiseHandled { .. }
            | Stmt::Def(_)
            | Stmt::Import(_)
            | Stmt::AddDepth(_)
            | Stmt::Class(_)
            | Stmt::Break
            | Stmt::Continue
            | Stmt::Unbind(_)
            | Stmt::NewCell(_)
            | Stmt::Reraise
            | Stmt::Unreachable => Vec::new(),
        }
    }

    /// Takes `v` to each statement, each expression and each variable right
    /// inside `self`.
    pub fn walk<V: Visit + ?Sized>(&mut self, v: &mut V) {
        match self {
            Stmt::Expr(value) | Stmt::Yield { value, .. } | Stmt::Exit(value) => v.expr(value),
            Stmt::Assign { targets, value } | Stmt::Spread { targets, value, .. } => {
                v.expr(value);
                for target in targets {
                    v.write(*target);
                }
            }
            Stmt::Copy { from, to } => {
                v.read(Place::Global(*from));
                v.write(*to);
            }
            Stmt::Unbind(place) | Stmt::NewCell(place) => v.write(*place),
            Stmt::Return(value) => {
                if let Some(value) = value {
                    v.expr(value);
                }
            }
            Stmt::Switch { value, arms, .. } => {
                v.expr(value);
                for (_, arm) in arms {
                    v.body(arm);
                }
            }
            Stmt::If { cond, then, else_ }
            | Stmt::While {
                cond,
                body: then,
                else_,
            } => {
                v.expr(cond);
                v.body(then);
                v.body(else_);
            }
            Stmt::ForRange {
                large,
                var,
                start,
                stop,
                step,
                body,
                else_,
                ..
            } => {
                for value in large.iter_mut().flat_map(|large| large.exprs()) {
                    v.expr(value);
                }
                v.expr(start);
                v.expr(stop);
                v.expr(step);
                v.write(*var);
                v.body(body);
                v.body(else_);
            }
            Stmt::Example(body) => v.body(body),
            Stmt::UnbindAfter { place, body, .. } => {
                v.body(body);
                v.write(*place);
            }
            Stmt::Finally { body, cleanup } => {
                v.body(body);
                v.body(cleanup);
            }
            Stmt::Try {
                body,
                handler,
                else_,
                ..
            } => {
                v.body(body);
                v.body(handler);
                v.body(else_);
            }
            Stmt::SetField { object, value, .. } | Stmt::UpdateField { object, value, .. } => {
                v.expr(object);
                v.expr(value);
            }
            Stmt::ClearField { object, .. } => v.expr(object),
            Stmt::StrSet {
                builder,
                index,
                value,
            } => {
                v.expr(builder);
                v.expr(index);
                v.expr(value);
            }
            Stmt::Raise { value, .. } | Stmt::RaiseHandled { missing: value, .. } => v.expr(value),
            Stmt::SetLink {
                exception, value, ..
            }
            | Stmt::SetHint {
                exception,
                hint: value,
            } => {
                v.expr(exception);
                v.expr(value);
            }
            Stmt::Def(_)
            | Stmt::Import(_)
            | Stmt::AddDepth(_)
            | Stmt::Class(_)
            | Stmt::Break
            | Stmt::Continue
            | Stmt::Reraise
            | Stmt::Unreachable => {}
        }
    }
}

impl Expr {
    /// Takes `v` to each statement, each expression and each variable right
    /// inside `self`.
    pub fn walk<V: Visit + ?Sized>(&mut self, v: &mut V) {
        match self {
            Expr::Str(_)
            | Expr::Int(_)
            | Expr::ClassId { .. }
            | Expr::Float(_)
            | Expr::Bool(_)
            | Expr::HasBinding(_)
            | Expr::BindingPlace(_)
            | Expr::BoundGlobals(_)
            | Expr::None
            | Expr::NotImplemented
            | Expr::Capture { .. }
            | Expr::Empty(_)
            | Expr::Caught(_)
            | Expr::Member { .. }
            | Expr::ExampleOutput
            | Expr::ExampleException
            | Expr::ArgsBytes
            | Expr::ReadStdin(_)
            | Expr::MachineConst { .. }
            | Expr::Unset(_)
            | Expr::LogicLeft(_)
            | Expr::Target(_)
            | Expr::Generator(_)
            | Expr::ChainLeft(_)
            | Expr::ChainRight(_)
            | Expr::Flush(_) => {}
            Expr::Load { place, .. } => v.read(*place),
            Expr::Widen { value, .. }
            | Expr::Narrow { value, .. }
            | Expr::IsNone(value)
            | Expr::IsBound(value)
            | Expr::IsBuiltinMethod(value)
            | Expr::BoundObject(value)
            | Expr::Unwrap(value)
            | Expr::SeenTuple { value, .. }
            | Expr::BoolAsInt(value)
            | Expr::IntAsFloat(value)
            | Expr::FloatNeg(value)
            | Expr::FloatAsInt(value)
            | Expr::FloatAbs(value)
            | Expr::FloatRound(value)
            | Expr::NotNone { value, .. }
            | Expr::Expect { value, .. }
            | Expr::Field { object: value, .. }
            | Expr::Link {
                exception: value, ..
            }
            | Expr::HasValue { object: value, .. }
            | Expr::IsExact { value, .. }
            | Expr::IsInstance { value, .. }
            | Expr::AsExact { value, .. }
            | Expr::InRepr(value)
            | Expr::After { value, .. }
            | Expr::MathCall { operand: value, .. }
            | Expr::FloatSqrt { operand: value, .. }
            | Expr::FloatFloor(value)
            | Expr::FloatCeil(value)
            | Expr::StrOf { operand: value, .. }
            | Expr::UniformRepr { value, .. }
            | Expr::UniformStr { value, .. }
            | Expr::WriteErr(value)
            | Expr::Write { value, .. }
            | Expr::Stop { text: value, .. }
            | Expr::StrNew { len: value, .. }
            | Expr::ArrayLen(value)
            | Expr::MemoryByte(value)
            | Expr::ArrayNew { len: value, .. }
            | Expr::DecimalValue(value)
            | Expr::ParseFloat(value)
            | Expr::Hash(value)
            | Expr::Plain(value)
            | Expr::IsOwnStr(value)
            | Expr::ClassIdOf(value)
            | Expr::Identity { object: value, .. }
            | Expr::MachineInt { value, .. }
            | Expr::MachineOfInt { value, .. }
            | Expr::MachineUnary { operand: value, .. }
            | Expr::CodePointIs { operand: value, .. }
            | Expr::Len { operand: value, .. }
            | Expr::Truth(value)
            | Expr::Not(value) => v.expr(value),
            Expr::Is(left, right)
            | Expr::Machine { left, right, .. }
            | Expr::Arith { left, right, .. }
            | Expr::IntegerArith { left, right, .. }
            | Expr::Bits { left, right, .. }
            | Expr::FloatArith { left, right, .. }
            | Expr::DuringRepr {
                object: left,
                value: right,
            }
            | Expr::Math2Call {
                x: left, y: right, ..
            }
            | Expr::Float2Call {
                x: left, y: right, ..
            }
            | Expr::Ldexp {
                x: left, i: right, ..
            }
            | Expr::FloatRoundDigits {
                operand: left,
                digits: right,
                ..
            }
            | Expr::Div { left, right, .. }
            | Expr::FloatPow { left, right, .. }
            | Expr::Concat { left, right, .. }
            | Expr::Repeat { left, right, .. }
            | Expr::UniformEq { left, right, .. }
            | Expr::Item {
                array: left,
                index: right,
                ..
            }
            | Expr::CodePoint {
                value: left,
                index: right,
            }
            | Expr::CaseAt {
                operand: left,
                index: right,
                ..
            }
            | Expr::Index {
                value: left,
                index: right,
                ..
            } => {
                v.expr(left);
                v.expr(right);
            }
            Expr::Fma { x, y, z, .. }
            | Expr::MulMod { a: x, b: y, m: z }
            | Expr::ArrayClear {
                array: x,
                start: y,
                count: z,
            }
            | Expr::SetItem {
                array: x,
                index: y,
                value: z,
            }
            | Expr::FloatDigits {
                value: x,
                mode: y,
                n: z,
            } => {
                v.expr(x);
                v.expr(y);
                v.expr(z);
            }
            Expr::Call { args: values, .. }
            | Expr::New { fields: values, .. }
            | Expr::Array { items: values, .. }
            | Expr::Join { parts: values, .. } => {
                for value in values {
                    v.expr(value);
                }
            }
            Expr::MinMax { first, rest, .. } => {
                v.expr(first);
                for value in rest {
                    v.expr(value);
                }
            }
            Expr::CallValue { callee, args, .. } => {
                v.expr(callee);
                for arg in args {
                    v.expr(arg);
                }
            }
            Expr::Closure {
                captures, defaults, ..
            } => {
                for value in defaults {
                    v.expr(value);
                }
                for captured in captures.iter_mut().flatten() {
                    match captured {
                        Captured::Value(value) => v.expr(value),
                        Captured::Cell(place) => v.read(*place),
                        Captured::Outer(_) => {}
                    }
                }
            }
            Expr::FuncDefault { value, .. } => v.expr(value),
            Expr::IsClose {
                a, b, tolerances, ..
            } => {
                v.expr(a);
                v.expr(b);
                for (_, value) in tolerances {
                    v.expr(value);
                }
            }
            Expr::CopyItems {
                dst,
                at,
                src,
                start,
                count,
            } => {
                for value in [dst, at, src, start, count] {
                    v.expr(value);
                }
            }
            Expr::Slice {
                value, start, stop, ..
            } => {
                v.expr(value);
                for bound in [start, stop].into_iter().flatten() {
                    v.expr(bound);
                }
            }
            Expr::Logic {
                left,
                test,
                value,
                right,
                ..
            } => {
                for value in [left, test, value, right] {
                    v.expr(value);
                }
            }
            Expr::Block { stmts, value } => {
                v.body(stmts);
                v.expr(value);
            }
            Expr::IfElse { cond, then, else_ } => {
                for value in [cond, then, else_] {
                    v.expr(value);
                }
            }
            Expr::Compare(first, rest) => {
                v.expr(first);
                for (_, value) in rest {
                    v.expr(value);
                }
            }
            Expr::Chain { first, links } => {
                v.expr(first);
                for (operand, test) in links {
                    v.expr(operand);
                    v.expr(test);
                }
            }
        }
    }
}
