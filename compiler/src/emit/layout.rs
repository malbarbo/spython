//! Where each class and each type of array of the program goes in the rec
//! group of the module, and what the struct of a class holds.

use wasm_encoder::{StorageType, ValType};

use super::module::{Composite, TypeIdx};
use super::repr::{UNIFORM, needs_flag};
use super::runtime::exc::CAUGHT;
use crate::ir::{ClassId, Identity, Link, Rep, UserClass};

/// The field of the id of the class, first in the root and in the struct
/// of each class, so each struct of a class is a subtype of the root.
const ID_FIELD: (StorageType, bool) = (StorageType::Val(ValType::I32), false);

/// The field of the identity of an object, after the id of the class, in
/// a class whose objects the program asks the identity of. It holds 0
/// until the first request gives the object its number, so it is mutable.
const IDENTITY_FIELD: (StorageType, bool) = (StorageType::Val(ValType::I32), true);

/// The types of the rec group, from `first`. The root of every object comes
/// first, with the id of its class. The struct of each class comes next,
/// each after the struct of its base, which may have a greater
/// [`ClassId`]. Then come the exact type of each class with subclasses,
/// each type of array, the struct of a value and the type of the code of
/// each type of function, then the struct of the values of each function that
/// captures variables, then the struct of a cell of each rep, and then the
/// node of the stack of the objects whose `repr` runs.
///
/// A struct of a class with subclasses is not final, and a `ref.cast` to
/// such a type costs more than one to a final type. The exact type of the
/// class is a final subtype with the same fields. `struct.new` makes it,
/// and each arm of a dispatch casts the object to it.
pub(crate) struct Layout {
    first: TypeIdx,
    classes: Vec<Shape>,
    /// The classes in the order of their structs in the rec group.
    order: Vec<ClassId>,
    /// The number of classes with subclasses.
    exacts: usize,
    /// The id of each class, by its [`ClassId`], and the last id of a class
    /// that descends from it.
    ids: Vec<(i32, i32)>,
    arrays: usize,
    funcs: usize,
    closures: usize,
    cells: usize,
    /// Whether the root has the field of the identity, which every object
    /// then has.
    all: bool,
    /// The root of every exception.
    raisable: ClassId,
    /// Whether each exception has the fields of its cause and of
    /// `__suppress_context__`.
    chained: bool,
    /// The type of a frame of the traceback, which the struct of every
    /// exception holds.
    frame: TypeIdx,
}

/// What the layout knows of a class.
struct Shape {
    base: Option<ClassId>,
    /// Whether the fields start with no value.
    unset: bool,
    /// The place of the exact type among the exact types, for a class with
    /// subclasses.
    exact: Option<usize>,
    /// The place of the struct among the structs of the classes, once
    /// [`Layout::place`] gives it one.
    place: Option<usize>,
    /// The place of each field in the struct, and `None` for a field of
    /// `None`, which keeps no value.
    slots: Vec<Option<u32>>,
    /// The place of the flag of each field, which tells whether the field
    /// has a value, for an optional field of a rep that [`needs_flag`].
    flags: Vec<Option<u32>>,
    /// Whether the objects of the class have the field of their identity.
    identity: bool,
}

impl Layout {
    pub fn new(
        first: TypeIdx,
        classes: &[UserClass],
        (arrays, funcs, closures, cells): (usize, usize, usize, usize),
        identity: &Identity,
        (raisable, frame, chained): (ClassId, TypeIdx, bool),
    ) -> Self {
        let mut children = vec![Vec::new(); classes.len()];
        for (i, class) in classes.iter().enumerate() {
            if let Some(base) = class.base {
                (children
                    .get_mut(base.index())
                    .expect("a class of the program"))
                .push(ClassId::new(i));
            }
        }
        let mut exacts = 0;
        let classes = (classes.iter().zip(&children))
            .map(|(class, children)| {
                let exact = (!children.is_empty()).then(|| {
                    exacts += 1;
                    exacts - 1
                });
                // The flag of a field comes right after the field, so a
                // subclass keeps the places of the struct of its base.
                let mut next = 0;
                let mut take = |keeps: bool| {
                    keeps.then(|| {
                        next += 1;
                        next - 1
                    })
                };
                let (slots, flags) = (class.fields.iter().zip(&class.optional))
                    .map(|(rep, optional)| {
                        let slot = take(*rep != Rep::None);
                        (slot, take(*optional && needs_flag(*rep)))
                    })
                    .unzip();
                Shape {
                    base: class.base,
                    unset: class.unset,
                    exact,
                    place: None,
                    slots,
                    flags,
                    identity: false,
                }
            })
            .collect();
        let mut layout = Layout {
            first,
            classes,
            order: Vec::new(),
            exacts,
            arrays,
            funcs,
            closures,
            cells,
            all: *identity == Identity::All,
            ids: Vec::new(),
            raisable,
            frame,
            chained,
        };
        for i in 0..layout.classes() {
            let class = ClassId::new(i);
            let root = layout.root_of(class);
            let shape = layout.classes.get_mut(i).expect("a class");
            shape.identity = match identity {
                Identity::All => true,
                Identity::Roots(roots) => roots.contains(&root),
            };
        }
        for class in (0..layout.classes()).map(ClassId::new) {
            layout.place(class);
        }
        layout.ids = layout.number(&children);
        layout
    }

    /// The id of each class and the last id of its descendants, in a
    /// preorder of the tree of the bases, so the ids of the classes that
    /// descend from a class follow its own. `children` holds the classes
    /// whose base is each class.
    fn number(&self, children: &[Vec<ClassId>]) -> Vec<(i32, i32)> {
        let mut ids = vec![(0, 0); self.classes()];
        let mut next = 0;
        let roots = (0..self.classes())
            .map(ClassId::new)
            .filter(|class| self.base(*class).is_none());
        for root in roots {
            number_from(root, children, &mut next, &mut ids);
        }
        ids
    }

    /// The id of `class`, which its objects hold in the root.
    pub fn id(&self, class: ClassId) -> i32 {
        self.ids(class).0
    }

    /// The id of each class of `classes`, in their order.
    pub fn ids_of(&self, classes: impl IntoIterator<Item = ClassId>) -> Vec<i32> {
        classes.into_iter().map(|class| self.id(class)).collect()
    }

    /// The id of `class`, or the last id of a class that descends from it
    /// when `last`.
    pub fn class_id(&self, class: ClassId, last: bool) -> i32 {
        let (first, end) = self.ids(class);
        if last { end } else { first }
    }

    /// The first and the last id of the classes that are `class` or descend
    /// from it.
    pub fn ids(&self, class: ClassId) -> (i32, i32) {
        *self.ids.get(class.index()).expect("a class of the program")
    }

    /// The class without a base that `class` descends from, or `class`
    /// itself when it has no base.
    pub fn root_of(&self, class: ClassId) -> ClassId {
        std::iter::successors(Some(class), |class| self.base(*class))
            .last()
            .expect("the chain starts at the class")
    }

    /// The root of every object, whose field holds the id of its class.
    pub fn root(&self) -> TypeIdx {
        self.first
    }

    /// Gives `class` the next place among the structs, after its base,
    /// unless it has one.
    fn place(&mut self, class: ClassId) {
        if self.shape(class).place.is_some() {
            return;
        }
        if let Some(base) = self.base(class) {
            self.place(base);
        }
        let place = self.order.len();
        self.order.push(class);
        self.classes
            .get_mut(class.index())
            .expect("a class of the program")
            .place = Some(place);
    }

    /// The classes in the order of their structs in the rec group.
    pub fn order(&self) -> &[ClassId] {
        &self.order
    }

    /// The number of classes of the program.
    pub fn classes(&self) -> usize {
        self.classes.len()
    }

    /// The number of types of function of the program.
    pub fn funcs(&self) -> usize {
        self.funcs
    }

    /// The number of types of the classes, with the root and the exact
    /// ones.
    pub fn class_types(&self) -> usize {
        1 + self.classes() + self.exacts
    }

    fn shape(&self, class: ClassId) -> &Shape {
        self.classes
            .get(class.index())
            .expect("a class of the program")
    }

    /// Returns `true` if a field of a reference of `class` is nullable,
    /// because an object starts with no value in its fields, `false`
    /// otherwise.
    pub fn unset(&self, class: ClassId) -> bool {
        self.shape(class).unset
    }

    /// The base of `class`, and `None` for a class without one.
    pub fn base(&self, class: ClassId) -> Option<ClassId> {
        self.shape(class).base
    }

    /// Returns `true` if `class` is `ancestor` or descends from it, `false`
    /// otherwise.
    pub fn descends(&self, class: ClassId, ancestor: ClassId) -> bool {
        std::iter::successors(Some(class), |class| self.base(*class)).any(|c| c == ancestor)
    }

    /// The struct of an object of `class`, the static type of a value of
    /// the class.
    pub fn class(&self, class: ClassId) -> TypeIdx {
        self.first
            .plus(1 + self.shape(class).place.expect("a placed class"))
    }

    /// The final type of an object whose class is exactly `class`.
    pub fn exact(&self, class: ClassId) -> TypeIdx {
        match self.shape(class).exact {
            Some(exact) => self.first.plus(1 + self.classes() + exact),
            None => self.class(class),
        }
    }

    /// The place of the field at `field` of `class` in its struct, after
    /// the fields of the root, and `None` for a field of `None`.
    pub fn slot(&self, class: ClassId, field: u32) -> Option<u32> {
        self.shape(class)
            .slots
            .get(field as usize)
            .expect("a field of the class")
            .map(|slot| slot + self.header(class))
    }

    /// The place of the flag of the field at `field` of `class` in its
    /// struct, after the fields of the root, for a field with a flag.
    pub fn flag(&self, class: ClassId, field: u32) -> Option<u32> {
        self.shape(class)
            .flags
            .get(field as usize)
            .expect("a field of the class")
            .map(|slot| slot + self.header(class))
    }

    /// Returns `true` if the objects of `class` have the field of their
    /// identity, `false` otherwise. Every object has it when `class` is
    /// `None`.
    pub fn has_identity(&self, class: Option<ClassId>) -> bool {
        match class {
            Some(class) => self.shape(class).identity,
            None => self.all,
        }
    }

    /// The place of the field of the identity, after the id of the class.
    pub const IDENTITY: u32 = 1;

    /// Returns `true` if the objects of `class` are exceptions, with the
    /// field of their traceback, `false` otherwise.
    pub fn has_traceback(&self, class: Option<ClassId>) -> bool {
        class.is_some_and(|class| self.root_of(class) == self.raisable)
    }

    /// The place of the field of the traceback of an exception of `class`,
    /// after the id of the class and the identity. The field holds a
    /// `(ref null $Frame)`, the innermost frame.
    pub fn traceback(&self, class: ClassId) -> u32 {
        debug_assert!(self.has_traceback(Some(class)), "an exception");
        1 + u32::from(self.has_identity(Some(class)))
    }

    /// The place of the field of the context of an exception of `class`,
    /// after the traceback. The field holds a `(ref null struct)`, the
    /// exception that a handler handled when the exception was raised.
    pub fn context(&self, class: ClassId) -> u32 {
        self.traceback(class) + 1
    }

    /// The place of the field of the hint of an exception of `class`, after
    /// the context. The field holds a `(ref null eq)`, the `str` that
    /// the traceback adds after the text of the exception, as the
    /// suggestion of a `NameError`, or the function that gives it.
    pub fn hint(&self, class: ClassId) -> u32 {
        self.context(class) + 1
    }

    /// The place of the field of the cause of an exception of `class`,
    /// after the hint, in a program that [`Self::is_chained`]. The field
    /// holds a `(ref null struct)`, the exception that `raise ... from ...`
    /// gives.
    pub fn cause(&self, class: ClassId) -> u32 {
        debug_assert!(self.chained, "a program that sets a cause");
        self.hint(class) + 1
    }

    /// The place of the field of `__suppress_context__` of an exception of
    /// `class`, after the cause. The field holds an `i32`, 1 when the
    /// traceback leaves out the context.
    pub fn suppress(&self, class: ClassId) -> u32 {
        self.cause(class) + 1
    }

    /// The place of the field of `link` of an exception of `class`.
    pub fn link(&self, class: ClassId, link: Link) -> u32 {
        match link {
            Link::Cause => self.cause(class),
            Link::Context => self.context(class),
            Link::Suppress => self.suppress(class),
        }
    }

    /// Returns `true` if each exception has the fields of its cause and of
    /// `__suppress_context__`, `false` otherwise.
    pub fn is_chained(&self) -> bool {
        self.chained
    }

    /// The type of a frame of the traceback.
    pub fn frame(&self) -> TypeIdx {
        self.frame
    }

    /// The fields that an object of `class` has before the fields of its
    /// class, or that every object has when `class` is `None`. The
    /// traceback, the context, the hint, the cause and the flag of
    /// `__suppress_context__` are not fields of the prelude, so the prelude
    /// does not see them. Only a program that sets a cause has the last
    /// two.
    fn header_fields(&self, class: Option<ClassId>) -> impl Iterator<Item = (StorageType, bool)> {
        let traceback = (StorageType::Val(self.frame.ref_to(true)), true);
        let context = (StorageType::Val(CAUGHT), true);
        let hint = (StorageType::Val(UNIFORM), true);
        let cause = (StorageType::Val(CAUGHT), true);
        let suppress = (StorageType::Val(ValType::I32), true);
        let exception = self.has_traceback(class);
        std::iter::once(ID_FIELD)
            .chain(self.has_identity(class).then_some(IDENTITY_FIELD))
            .chain(exception.then_some(traceback))
            .chain(exception.then_some(context))
            .chain(exception.then_some(hint))
            .chain((exception && self.chained).then_some(cause))
            .chain((exception && self.chained).then_some(suppress))
    }

    /// The number of fields that an object of `class` has before the fields
    /// of its class.
    pub fn header(&self, class: ClassId) -> u32 {
        u32::try_from(self.header_fields(Some(class)).count()).expect("a few fields")
    }

    /// Returns `true` if `class` has subclasses, `false` otherwise.
    pub fn is_open(&self, class: ClassId) -> bool {
        self.shape(class).exact.is_some()
    }

    /// The array of the type of array at `array`.
    pub fn array(&self, array: usize) -> TypeIdx {
        assert!(array < self.arrays, "a type of array of the program");
        self.first.plus(self.class_types() + array)
    }

    /// The struct of a value of the type of function at `func`, and the
    /// type of its code, which takes the value before the parameters.
    pub fn func(&self, func: usize) -> (TypeIdx, TypeIdx) {
        assert!(func < self.funcs, "a type of function of the program");
        let ty = self.first.plus(self.class_types() + self.arrays + 2 * func);
        (ty, ty.plus(1))
    }

    /// The struct of a value of the function at `closure` among the
    /// functions that capture variables, a final subtype of the struct of
    /// its type of function.
    pub fn closure(&self, closure: usize) -> TypeIdx {
        assert!(closure < self.closures, "a function that captures");
        self.first
            .plus(self.class_types() + self.arrays + 2 * self.funcs + closure)
    }

    /// The struct of a cell of the rep at `cell` among the reps of cells.
    pub fn cell(&self, cell: usize) -> TypeIdx {
        assert!(cell < self.cells, "a rep of a cell");
        self.first
            .plus(self.class_types() + self.arrays + 2 * self.funcs + self.closures + cell)
    }

    /// The node of the stack of the objects whose `repr` runs.
    pub fn repr_node(&self) -> TypeIdx {
        self.first
            .plus(self.class_types() + self.arrays + 2 * self.funcs + self.closures + self.cells)
    }

    /// The struct of the root of every object, with the id of its class
    /// and the identity of the object when every object has one.
    pub fn root_struct(&self) -> Composite {
        Composite::Struct(self.header_fields(None).collect())
    }

    /// The struct of an object of `class`, with the fields before the
    /// fields of its class and then a field of each type of `fields`,
    /// mutable when `mutable` is `true`.
    pub fn class_struct(&self, class: ClassId, fields: &[ValType], mutable: bool) -> Composite {
        Composite::Struct(
            self.header_fields(Some(class))
                .chain(fields.iter().map(|&ty| (StorageType::Val(ty), mutable)))
                .collect(),
        )
    }
}

/// Numbers `class` and then the classes that descend from it, in preorder.
fn number_from(class: ClassId, children: &[Vec<ClassId>], next: &mut i32, ids: &mut [(i32, i32)]) {
    let id = *next;
    *next += 1;
    for child in children.get(class.index()).expect("a class of the program") {
        number_from(*child, children, next, ids);
    }
    *ids.get_mut(class.index()).expect("a class of the program") = (id, *next - 1);
}
