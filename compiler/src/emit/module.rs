//! The state of the module and the state of one function while they are
//! emitted.

use std::collections::HashMap;
use std::ops::Range;

use wasm_encoder::{
    ArrayType, BlockType, Catch, CodeSection, CompositeInnerType, CompositeType, ConstExpr,
    DataCountSection, DataSection, ElementSection, Elements, EntityType, ExportKind, ExportSection,
    FieldType, Function, FunctionSection, GlobalSection, GlobalType, HeapType, Ieee64,
    ImportSection, InstructionSink, MemArg, MemorySection, MemoryType, Module, RefType,
    StorageType, StructType, SubType, TagKind, TagSection, TagType, TypeSection, ValType,
};
use wasmparser::{Parser, Payload};

use crate::ir::SiteId;

mod builtins;

pub(crate) use builtins::free_memory;

/// The size of a page of linear memory.
const PAGE: u64 = 65536;

/// The index of a function in the module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct FuncIdx(u32);

/// The index of a global in the module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GlobalIdx(u32);

/// The index of a type in the module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TypeIdx(u32);

impl TypeIdx {
    pub fn heap_type(self) -> HeapType {
        HeapType::Concrete(self.0)
    }

    /// The index of the type in the type section.
    pub fn index(self) -> u32 {
        self.0
    }

    /// The type `n` places after this one.
    pub fn plus(self, n: usize) -> TypeIdx {
        TypeIdx(self.0 + u32::try_from(n).expect("fewer than 2^32 types"))
    }

    /// The type of a reference to a value of this type.
    pub fn ref_to(self, nullable: bool) -> ValType {
        ValType::Ref(RefType {
            nullable,
            heap_type: self.heap_type(),
        })
    }
}

/// A type of a rec group.
pub(crate) enum Composite {
    /// A struct with the fields, each with its type and whether it is
    /// mutable.
    Struct(Vec<(StorageType, bool)>),
    /// An array of the type, which is mutable when the `bool` is `true`.
    Array(StorageType, bool),
    /// A function with the parameters and the results.
    Func(Vec<ValType>, Vec<ValType>),
}

/// The index of an exception tag in the module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TagIdx(u32);

/// The index of a data segment in the module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DataIdx(u32);

/// The index of a local, or of a parameter, in a function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LocalIdx(u32);

/// The most values that one function of the code before the program
/// builds. Cranelift takes a time that grows as n^2.8 with the allocations
/// in one function, as jwonder measured.
const PER_INIT: usize = 64;

pub(crate) struct ModuleState {
    /// The types in the order of their indices. A reserved type has no
    /// definition yet.
    types: Vec<Option<SubType>>,
    /// The number of types in each rec group, in the order of `types`. A
    /// type outside a group counts as a group of one type.
    type_groups: Vec<usize>,
    func_types: HashMap<(Vec<ValType>, Vec<ValType>), TypeIdx>,
    array_types: HashMap<(StorageType, bool), TypeIdx>,
    /// The imports, which are all functions.
    imports: ImportSection,
    /// The type and the body of each function the module defines, in the
    /// order of their indices. A reserved function has no body yet.
    funcs: Vec<(TypeIdx, Option<Function>)>,
    memories: MemorySection,
    tags: TagSection,
    globals: GlobalSection,
    exports: ExportSection,
    /// The functions that the code takes a reference to.
    declared: Vec<u32>,
    data: DataSection,
    /// The code `_start` runs before the program, which fills the globals,
    /// in pieces of at most [`PER_INIT`] values.
    init: Vec<Vec<u8>>,
    init_values: usize,
    /// The code of each function that runs the code of a Python frame, by
    /// the index of the function among the functions the module defines.
    frames: Vec<(usize, Vec<SiteRange>)>,
    builtins: builtins::Linked,
}

/// The code from `start` to `end` that runs at `site`. Inside a function,
/// both count from the start of its instructions, and in [`CodeMap`] they
/// count from the start of the module.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SiteRange {
    pub start: u32,
    pub end: u32,
    pub site: SiteId,
}

/// Where the code of the Python frames is in the module.
pub(crate) struct CodeMap {
    /// The code of each function that runs the code of a Python frame.
    frames: Vec<Range<u32>>,
    /// The code of the frame of the module, the outermost frame.
    module: Range<u32>,
    sites: Vec<SiteRange>,
}

impl CodeMap {
    /// Returns `true` if the instruction at `offset` runs in a Python
    /// frame, `false` if it is of a function of the runtime.
    pub fn in_a_frame(&self, offset: u32) -> bool {
        self.frames.iter().any(|code| code.contains(&offset))
    }

    /// Returns `true` if the instruction at `offset` runs in the frame of
    /// the module, `false` otherwise.
    pub fn in_the_module(&self, offset: u32) -> bool {
        self.module.contains(&offset)
    }

    /// The site that the instruction at `offset` runs at, the innermost of
    /// the ones around it, and `None` for code without a site.
    pub fn site(&self, offset: u32) -> Option<SiteId> {
        (self.sites.iter())
            .filter(|range| range.start <= offset && offset < range.end)
            .max_by_key(|range| range.start)
            .map(|range| range.site)
    }
}

impl ModuleState {
    pub fn new() -> Self {
        ModuleState {
            types: Vec::new(),
            type_groups: Vec::new(),
            func_types: HashMap::new(),
            array_types: HashMap::new(),
            imports: ImportSection::new(),
            funcs: Vec::new(),
            memories: MemorySection::new(),
            tags: TagSection::new(),
            globals: GlobalSection::new(),
            exports: ExportSection::new(),
            declared: Vec::new(),
            data: DataSection::new(),
            init: Vec::new(),
            init_values: 0,
            frames: Vec::new(),
            builtins: builtins::Linked::default(),
        }
    }

    pub fn func_type(&mut self, params: &[ValType], results: &[ValType]) -> TypeIdx {
        let key = (params.to_vec(), results.to_vec());
        if let Some(&index) = self.func_types.get(&key) {
            return index;
        }
        let func = Composite::Func(key.0.clone(), key.1.clone());
        let index = self.add_type(sub_type(&func, None, true));
        self.func_types.insert(key, index);
        index
    }

    pub fn array_type(&mut self, element: StorageType, mutable: bool) -> TypeIdx {
        if let Some(&index) = self.array_types.get(&(element, mutable)) {
            return index;
        }
        let index = self.array_subtype(element, mutable, None, true);
        self.array_types.insert((element, mutable), index);
        index
    }

    /// The array type of `array_type(element, mutable)`, which is open to a
    /// subtype. Each later call of [`Self::array_type`] gives it.
    pub fn open_array_type(&mut self, element: StorageType, mutable: bool) -> TypeIdx {
        assert!(
            !self.array_types.contains_key(&(element, mutable)),
            "an open array type before its other uses"
        );
        let index = self.array_subtype(element, mutable, None, false);
        self.array_types.insert((element, mutable), index);
        index
    }

    /// An array type with `base` as its supertype, which is final when
    /// `is_final` is `true`.
    pub fn array_subtype(
        &mut self,
        element: StorageType,
        mutable: bool,
        base: Option<TypeIdx>,
        is_final: bool,
    ) -> TypeIdx {
        self.add_type(sub_type(
            &Composite::Array(element, mutable),
            base,
            is_final,
        ))
    }

    /// A struct type with the fields, each with its type and whether it is
    /// mutable.
    pub fn struct_type(&mut self, fields: &[(StorageType, bool)]) -> TypeIdx {
        let index = self.reserve_struct();
        self.define_struct(index, fields);
        index
    }

    /// The index of a new struct type, whose fields
    /// [`Self::define_struct`] gives later.
    pub fn reserve_struct(&mut self) -> TypeIdx {
        let index = self.next_type_index();
        self.types.push(None);
        self.type_groups.push(1);
        index
    }

    /// Gives the fields of a reserved struct type. A field can refer to the
    /// struct and to the types before it.
    pub fn define_struct(&mut self, index: TypeIdx, fields: &[(StorageType, bool)]) {
        for (field, _) in fields {
            if let StorageType::Val(ValType::Ref(RefType {
                heap_type: HeapType::Concrete(target),
                ..
            })) = field
            {
                assert!(
                    *target <= index.0,
                    "a field of type {} refers to the later type {target}",
                    index.0
                );
            }
        }
        let slot = self
            .types
            .get_mut(index.0 as usize)
            .expect("a reserved type");
        assert!(slot.is_none(), "type {} defined twice", index.0);
        *slot = Some(sub_type(&Composite::Struct(fields.to_vec()), None, true));
    }

    fn add_type(&mut self, ty: SubType) -> TypeIdx {
        let index = self.next_type_index();
        self.types.push(Some(ty));
        self.type_groups.push(1);
        index
    }

    /// An empty rec group, whose first type will have the index
    /// [`Self::next_type_index`].
    pub fn rec_group(&self) -> RecGroup {
        RecGroup {
            first: self.next_type_index(),
            types: Vec::new(),
        }
    }

    /// Adds the types of `group`, which was made after the last type of the
    /// module.
    pub fn add_group(&mut self, group: RecGroup) {
        assert_eq!(
            group.first,
            self.next_type_index(),
            "a type added while the group was built shifts its indices"
        );
        self.type_groups.push(group.types.len());
        self.types.extend(group.types.into_iter().map(Some));
    }

    /// The index the next type will have.
    pub fn next_type_index(&self) -> TypeIdx {
        TypeIdx(u32::try_from(self.types.len()).expect("fewer than 2^32 types"))
    }

    /// An exception tag whose payload is the parameters of `func_type`.
    pub fn tag(&mut self, func_type: TypeIdx) -> TagIdx {
        self.tags.tag(TagType {
            kind: TagKind::Exception,
            func_type_idx: func_type.0,
        });
        TagIdx(self.tags.len() - 1)
    }

    /// Imports a function. The imports have to come before every function
    /// the module defines, because they take the first indices.
    pub fn import_func(&mut self, module: &str, name: &str, ty: TypeIdx) -> FuncIdx {
        assert!(
            self.funcs.is_empty(),
            "an import after a defined function shifts its index"
        );
        self.imports
            .import(module, name, EntityType::Function(ty.0));
        FuncIdx(self.imports.len() - 1)
    }

    /// The index of a new function, whose body [`Self::define`] gives later.
    pub fn reserve(&mut self, ty: TypeIdx) -> FuncIdx {
        self.funcs.push((ty, None));
        FuncIdx(
            self.imports.len()
                + u32::try_from(self.funcs.len() - 1).expect("fewer than 2^32 functions"),
        )
    }

    pub fn define(&mut self, index: FuncIdx, body: Function) {
        let slot = self
            .funcs
            .get_mut((index.0 - self.imports.len()) as usize)
            .expect("a reserved function");
        assert!(slot.1.is_none(), "function {} defined twice", index.0);
        slot.1 = Some(body);
    }

    /// Defines the function of a Python frame, which runs `prefix` before
    /// the code of `f`.
    pub fn define_frame(&mut self, index: FuncIdx, f: FuncState, prefix: &[u8]) {
        let shift = u32::try_from(prefix.len()).expect("a prefix shorter than 2^32 bytes");
        let sites: Vec<SiteRange> = f
            .sites
            .iter()
            .map(|range| SiteRange {
                start: range.start + shift,
                end: range.end + shift,
                site: range.site,
            })
            .collect();
        // A function without a site never shows in a traceback. The
        // constructor of a dataclass has a frame only for the limit of the
        // recursion.
        if !sites.is_empty() {
            self.frames
                .push(((index.0 - self.imports.len()) as usize, sites));
        }
        self.define(index, f.finish_with_prefix(prefix));
    }

    /// The sink for the code of a new value that `_start` builds before the
    /// program, which ends with the value in a global.
    pub fn init_value(&mut self) -> Ins<'_> {
        if self.init_values.is_multiple_of(PER_INIT) {
            self.init.push(Vec::new());
        }
        self.init_values += 1;
        Ins::new(self.init.last_mut().expect("a piece of the code"))
    }

    /// Defines a function for each piece of the code before the program,
    /// and returns the code that calls them in order.
    pub fn take_init(&mut self) -> Vec<u8> {
        let ty = self.func_type(&[], &[]);
        let mut calls = Vec::new();
        for piece in std::mem::take(&mut self.init) {
            let mut f = FuncState::new(0);
            f.code = piece;
            let func = self.add_func(ty, f.finish());
            Ins::new(&mut calls).call(func);
        }
        calls
    }

    pub fn add_func(&mut self, ty: TypeIdx, body: Function) -> FuncIdx {
        let index = self.reserve(ty);
        self.define(index, body);
        index
    }

    /// A memory with at least `bytes` bytes, exported as `export`.
    pub fn memory(&mut self, export: &str, bytes: i32) {
        let bytes = u64::try_from(bytes).expect("a positive size");
        self.memories.memory(MemoryType {
            minimum: bytes.div_ceil(PAGE),
            maximum: None,
            memory64: false,
            shared: false,
            page_size_log2: None,
        });
        self.exports.export(export, ExportKind::Memory, 0);
    }

    pub fn global(&mut self, ty: ValType, init: &ConstExpr) -> GlobalIdx {
        self.globals.global(
            GlobalType {
                val_type: ty,
                mutable: true,
                shared: false,
            },
            init,
        );
        GlobalIdx(self.globals.len() - 1)
    }

    /// Declares that the code takes a reference to `func`.
    pub fn declare_func(&mut self, func: FuncIdx) {
        if !self.declared.contains(&func.0) {
            self.declared.push(func.0);
        }
    }

    /// A global that holds a new struct of `ty`, whose fields are a
    /// reference to `func` and, with `identity`, a 0 for the identity.
    pub fn func_global(&mut self, ty: TypeIdx, func: FuncIdx, identity: bool) -> GlobalIdx {
        let init = ConstExpr::extended(
            std::iter::once(wasm_encoder::Instruction::RefFunc(func.0))
                .chain(identity.then_some(wasm_encoder::Instruction::I32Const(0)))
                .chain([wasm_encoder::Instruction::StructNew(ty.0)]),
        );
        self.global(ty.ref_to(true), &init)
    }

    pub fn passive_data(&mut self, bytes: Vec<u8>) -> DataIdx {
        self.data.passive(bytes);
        DataIdx(self.data.len() - 1)
    }

    pub fn export_func(&mut self, name: &str, index: FuncIdx) {
        self.exports.export(name, ExportKind::Func, index.0);
    }

    /// The bytes of the module, with the place of the code of the Python
    /// frames. The function `module_frame` runs the frame of the module.
    pub fn finish(mut self, module_frame: FuncIdx) -> (Vec<u8>, CodeMap) {
        self.link_builtins();
        let types = type_section(self.types, &self.type_groups);
        let mut functions = FunctionSection::new();
        let mut code = CodeSection::new();
        for (index, (ty, body)) in self.funcs.iter().enumerate() {
            functions.function(ty.0);
            let body = body
                .as_ref()
                .unwrap_or_else(|| panic!("function {index} reserved and never defined"));
            code.function(body);
        }
        let mut module = Module::new();
        module
            .section(&types)
            .section(&self.imports)
            .section(&functions)
            .section(&self.memories)
            .section(&self.tags)
            .section(&self.globals)
            .section(&self.exports);
        if !self.declared.is_empty() {
            let mut elements = ElementSection::new();
            elements.declared(Elements::Functions(self.declared.as_slice().into()));
            module.section(&elements);
        }
        module
            .section(&DataCountSection {
                count: self.data.len(),
            })
            .section(&code)
            .section(&self.data);
        let bytes = module.finish();
        let map = code_map(
            &bytes,
            &self.frames,
            (module_frame.0 - self.imports.len()) as usize,
        );
        (bytes, map)
    }
}

/// The types of a rec group, so no two of them are the same type. A type
/// can refer to a type of the group by the index that it will have.
pub(crate) struct RecGroup {
    first: TypeIdx,
    types: Vec<SubType>,
}

impl RecGroup {
    /// Adds `composite` as the type `ty`, the next index of the group. Its
    /// supertype `base` comes before it, and it is final when `is_final`.
    pub fn push(
        &mut self,
        ty: TypeIdx,
        composite: &Composite,
        base: Option<TypeIdx>,
        is_final: bool,
    ) {
        assert_eq!(
            ty,
            self.first.plus(self.types.len()),
            "a type out of its place in the rec group"
        );
        self.types.push(sub_type(composite, base, is_final));
    }
}

/// The type of `composite`, with `base` as its supertype, which is final
/// when `is_final` is `true`.
fn sub_type(composite: &Composite, base: Option<TypeIdx>, is_final: bool) -> SubType {
    let field = |&(element_type, mutable): &(StorageType, bool)| FieldType {
        element_type,
        mutable,
    };
    let inner = match composite {
        Composite::Struct(fields) => CompositeInnerType::Struct(StructType {
            fields: fields.iter().map(field).collect(),
        }),
        Composite::Array(element_type, mutable) => {
            CompositeInnerType::Array(ArrayType(field(&(*element_type, *mutable))))
        }
        Composite::Func(params, results) => CompositeInnerType::Func(wasm_encoder::FuncType::new(
            params.iter().copied(),
            results.iter().copied(),
        )),
    };
    SubType {
        is_final,
        supertype_idxs: base.map(TypeIdx::index).into_iter().collect(),
        composite_type: CompositeType {
            inner,
            shared: false,
            descriptor: None,
            describes: None,
        },
    }
}

/// The section of `types`, where each number of `groups` is the number of
/// types in the next rec group.
fn type_section(types: Vec<Option<SubType>>, groups: &[usize]) -> TypeSection {
    let mut section = TypeSection::new();
    let mut types = types
        .into_iter()
        .enumerate()
        .map(|(index, ty)| ty.unwrap_or_else(|| panic!("type {index} reserved and never defined")));
    for &len in groups {
        let group: Vec<SubType> = types.by_ref().take(len).collect();
        match group.as_slice() {
            [ty] => section.ty().subtype(ty),
            _ => section.ty().rec(group),
        }
    }
    section
}

/// The offsets in `bytes` of the code of `frames`, whose ranges count from
/// the start of the instructions of their function. The function `module`
/// runs the frame of the module.
fn code_map(bytes: &[u8], frames: &[(usize, Vec<SiteRange>)], module: usize) -> CodeMap {
    let mut bodies = Vec::new();
    for payload in Parser::new(0).parse_all(bytes) {
        if let Payload::CodeSectionEntry(body) = payload.expect("a module the emitter made") {
            let start = body
                .get_operators_reader()
                .expect("a body the emitter made")
                .original_position();
            bodies.push((body.range(), start));
        }
    }
    let (range, _) = bodies.get(module).expect("a function the module defines");
    let mut map = CodeMap {
        frames: Vec::new(),
        module: offset(range.start)..offset(range.end),
        sites: Vec::new(),
    };
    for (func, sites) in frames {
        let (range, start) = bodies.get(*func).expect("a function the module defines");
        map.frames.push(offset(range.start)..offset(range.end));
        let start = offset(*start);
        map.sites.extend(sites.iter().map(|range| SiteRange {
            start: start + range.start,
            end: start + range.end,
            site: range.site,
        }));
    }
    map
}

fn offset(n: impl TryInto<u32>) -> u32 {
    n.try_into()
        .unwrap_or_else(|_| panic!("a module shorter than 2^32 bytes"))
}

/// A block, loop or `if` that a branch can go to.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Label(u32);

/// The locals and the code of a function while it is emitted. A local is
/// added when the code asks for one.
pub(crate) struct FuncState {
    params: u32,
    locals: Vec<ValType>,
    /// The temporaries that no code uses now.
    free: Vec<(ValType, LocalIdx)>,
    /// The temporaries that the code uses now.
    used: Vec<(ValType, LocalIdx)>,
    /// The label of each block that the code is in, the innermost last.
    blocks: Vec<Label>,
    labels: u32,
    code: Vec<u8>,
    sites: Vec<SiteRange>,
}

impl FuncState {
    pub fn new(params: u32) -> Self {
        FuncState {
            params,
            locals: Vec::new(),
            free: Vec::new(),
            used: Vec::new(),
            blocks: Vec::new(),
            labels: 0,
            code: Vec::new(),
            sites: Vec::new(),
        }
    }

    /// The offset of the next instruction from the start of the code.
    pub fn position(&self) -> u32 {
        u32::try_from(self.code.len()).expect("a function shorter than 2^32 bytes")
    }

    /// Marks the code from `start` to the next instruction as code that
    /// runs at `site`.
    pub fn mark(&mut self, start: u32, site: SiteId) {
        let end = self.position();
        self.sites.push(SiteRange { start, end, site });
    }

    /// The parameter at `index`, the first parameter at 0.
    pub fn param(&self, index: u32) -> LocalIdx {
        assert!(index < self.params, "a parameter of the function");
        LocalIdx(index)
    }

    pub fn local(&mut self, ty: ValType) -> LocalIdx {
        self.locals.push(ty);
        LocalIdx(
            self.params + u32::try_from(self.locals.len() - 1).expect("fewer than 2^32 locals"),
        )
    }

    /// A local for a value that lives inside one expression, which goes
    /// back with `free`. Its value is whatever the last user left, so the
    /// code sets it before it reads it.
    pub fn temp(&mut self, ty: ValType) -> LocalIdx {
        let temp = match self.free.iter().position(|&(free, _)| free == ty) {
            Some(i) => self.free.swap_remove(i).1,
            None => self.local(ty),
        };
        self.used.push((ty, temp));
        temp
    }

    /// The temporaries that the code uses now, with their types.
    pub fn used_temps(&self) -> &[(ValType, LocalIdx)] {
        &self.used
    }

    /// Gives back `temp`, which a second call would give to two users.
    pub fn free(&mut self, temp: LocalIdx) {
        let at = (self.used.iter().position(|(_, used)| *used == temp))
            .expect("a temporary that the code uses");
        self.free.push(self.used.remove(at));
    }

    /// The sink for the instructions other than those of blocks and
    /// branches, which go through the methods of `FuncState` so that a
    /// branch names its target by a label.
    pub fn ins(&mut self) -> Ins<'_> {
        Ins::new(&mut self.code)
    }

    fn raw(&mut self) -> InstructionSink<'_> {
        InstructionSink::new(&mut self.code)
    }

    pub fn block(&mut self, ty: BlockType) -> Label {
        self.raw().block(ty);
        self.open()
    }

    pub fn loop_(&mut self, ty: BlockType) -> Label {
        self.raw().loop_(ty);
        self.open()
    }

    pub fn if_(&mut self, ty: BlockType) -> Label {
        self.raw().if_(ty);
        self.open()
    }

    /// Opens a `try_table` whose `catch` goes to `target` with the
    /// exception of `tag`.
    pub fn try_table(&mut self, ty: BlockType, tag: TagIdx, target: Label) -> Label {
        let label = self.depth(target);
        self.raw().try_table(ty, [Catch::One { tag: tag.0, label }]);
        self.open()
    }

    pub fn else_(&mut self) {
        self.raw().else_();
    }

    pub fn end(&mut self) {
        self.blocks.pop().expect("an end closes a block");
        self.raw().end();
    }

    pub fn br(&mut self, target: Label) {
        let depth = self.depth(target);
        self.raw().br(depth);
    }

    pub fn br_if(&mut self, target: Label) {
        let depth = self.depth(target);
        self.raw().br_if(depth);
    }

    /// Pops an `i32` and goes to the target at that place in `targets`, or
    /// to `default` past their end.
    pub fn br_table(&mut self, targets: &[Label], default: Label) {
        let targets: Vec<u32> = targets.iter().map(|target| self.depth(*target)).collect();
        let default = self.depth(default);
        self.raw().br_table(targets, default);
    }

    /// Goes to `target` with the reference on the stack when it is a
    /// reference to `to` that is not null, and leaves it there otherwise.
    pub fn br_on_cast(&mut self, target: Label, to: TypeIdx) {
        let depth = self.depth(target);
        let any = RefType {
            nullable: true,
            heap_type: HeapType::Abstract {
                shared: false,
                ty: wasm_encoder::AbstractHeapType::Eq,
            },
        };
        self.raw().br_on_cast(
            depth,
            any,
            RefType {
                nullable: false,
                heap_type: to.heap_type(),
            },
        );
    }

    fn open(&mut self) -> Label {
        let label = Label(self.labels);
        self.labels += 1;
        self.blocks.push(label);
        label
    }

    /// How many blocks the code is in inside `target`.
    fn depth(&self, target: Label) -> u32 {
        let inner = self
            .blocks
            .iter()
            .rev()
            .position(|&label| label == target)
            .expect("a branch to a block that the code is in");
        u32::try_from(inner).expect("fewer than 2^32 blocks")
    }

    /// The function, with `prefix` run before its own code. `prefix` uses
    /// no local.
    fn finish_with_prefix(self, prefix: &[u8]) -> Function {
        assert!(self.blocks.is_empty(), "a block without an end");
        let mut function = Function::new_with_locals_types(self.locals);
        function.raw(prefix.iter().copied());
        function.raw(self.code);
        function.instructions().end();
        function
    }

    pub fn finish(self) -> Function {
        self.finish_with_prefix(&[])
    }
}

/// The sink for the instructions of a function, whose indices have the
/// type of what they index.
pub(crate) struct Ins<'a>(InstructionSink<'a>);

/// Methods of [`Ins`] that pass their arguments to the method of
/// [`InstructionSink`] with the same name.
macro_rules! same {
    ($($name:ident($($arg:ident: $ty:ty),*);)*) => {
        $(
            pub fn $name(&mut self, $($arg: $ty),*) -> &mut Self {
                self.0.$name($($arg),*);
                self
            }
        )*
    };
}

impl<'a> Ins<'a> {
    /// The sink for the instructions in `code`.
    pub fn new(code: &'a mut Vec<u8>) -> Self {
        Ins(InstructionSink::new(code))
    }

    pub fn call(&mut self, func: FuncIdx) -> &mut Self {
        self.0.call(func.0);
        self
    }

    pub fn throw(&mut self, tag: TagIdx) -> &mut Self {
        self.0.throw(tag.0);
        self
    }

    pub fn local_get(&mut self, local: LocalIdx) -> &mut Self {
        self.0.local_get(local.0);
        self
    }

    pub fn local_set(&mut self, local: LocalIdx) -> &mut Self {
        self.0.local_set(local.0);
        self
    }

    pub fn local_tee(&mut self, local: LocalIdx) -> &mut Self {
        self.0.local_tee(local.0);
        self
    }

    pub fn global_get(&mut self, global: GlobalIdx) -> &mut Self {
        self.0.global_get(global.0);
        self
    }

    pub fn global_set(&mut self, global: GlobalIdx) -> &mut Self {
        self.0.global_set(global.0);
        self
    }

    pub fn data_drop(&mut self, data: DataIdx) -> &mut Self {
        self.0.data_drop(data.0);
        self
    }

    pub fn struct_new(&mut self, ty: TypeIdx) -> &mut Self {
        self.0.struct_new(ty.0);
        self
    }

    pub fn struct_new_default(&mut self, ty: TypeIdx) -> &mut Self {
        self.0.struct_new_default(ty.0);
        self
    }

    /// Tests whether a reference is a non-null reference to `ty`.
    pub fn ref_test(&mut self, ty: HeapType) -> &mut Self {
        self.0.ref_test_non_null(ty);
        self
    }

    /// Tests whether a reference is null or a reference to `ty`.
    pub fn ref_test_nullable(&mut self, ty: HeapType) -> &mut Self {
        self.0.ref_test_nullable(ty);
        self
    }

    /// Casts a reference to `ty`, and null too when `nullable`.
    pub fn ref_cast(&mut self, ty: HeapType, nullable: bool) -> &mut Self {
        if nullable {
            self.0.ref_cast_nullable(ty);
        } else {
            self.0.ref_cast_non_null(ty);
        }
        self
    }

    pub fn struct_get(&mut self, ty: TypeIdx, field: u32) -> &mut Self {
        self.0.struct_get(ty.0, field);
        self
    }

    pub fn ref_func(&mut self, func: FuncIdx) -> &mut Self {
        self.0.ref_func(func.0);
        self
    }

    pub fn call_ref(&mut self, ty: TypeIdx) -> &mut Self {
        self.0.call_ref(ty.0);
        self
    }

    pub fn struct_set(&mut self, ty: TypeIdx, field: u32) -> &mut Self {
        self.0.struct_set(ty.0, field);
        self
    }

    pub fn array_new_default(&mut self, ty: TypeIdx) -> &mut Self {
        self.0.array_new_default(ty.0);
        self
    }

    pub fn array_new_fixed(&mut self, ty: TypeIdx, len: u32) -> &mut Self {
        self.0.array_new_fixed(ty.0, len);
        self
    }

    pub fn array_new_data(&mut self, ty: TypeIdx, data: DataIdx) -> &mut Self {
        self.0.array_new_data(ty.0, data.0);
        self
    }

    pub fn array_get(&mut self, ty: TypeIdx) -> &mut Self {
        self.0.array_get(ty.0);
        self
    }

    pub fn array_get_u(&mut self, ty: TypeIdx) -> &mut Self {
        self.0.array_get_u(ty.0);
        self
    }

    pub fn array_set(&mut self, ty: TypeIdx) -> &mut Self {
        self.0.array_set(ty.0);
        self
    }

    pub fn array_copy(&mut self, dst: TypeIdx, src: TypeIdx) -> &mut Self {
        self.0.array_copy(dst.0, src.0);
        self
    }

    pub fn array_fill(&mut self, ty: TypeIdx) -> &mut Self {
        self.0.array_fill(ty.0);
        self
    }

    same! {
        array_len();
        drop();
        memory_copy(dst: u32, src: u32);
        ref_as_non_null();
        ref_eq();
        ref_is_null();
        ref_i31();
        i31_get_s();
        memory_size(mem: u32);
        memory_grow(mem: u32);
        ref_null(ty: HeapType);
        return_();
        select();
        unreachable();
        i32_const(value: i32);
        i32_load(arg: MemArg);
        i32_load8_u(arg: MemArg);
        i32_store(arg: MemArg);
        i32_store8(arg: MemArg);
        i32_add();
        i32_and();
        i32_div_s();
        i32_eq();
        i32_eqz();
        i32_ge_s();
        i32_ge_u();
        i32_gt_s();
        i32_gt_u();
        i32_le_s();
        i32_le_u();
        i32_lt_s();
        i32_lt_u();
        i32_mul();
        i32_ne();
        i32_or();
        i32_rem_s();
        i32_shl();
        i32_shr_s();
        i32_shr_u();
        i32_sub();
        i32_trunc_f64_s();
        i32_wrap_i64();
        i32_xor();
        i64_const(value: i64);
        i64_add();
        i64_and();
        i64_clz();
        i64_div_s();
        i64_div_u();
        i64_eq();
        i64_eqz();
        i64_extend_i32_s();
        i64_extend_i32_u();
        i64_ge_u();
        i64_gt_u();
        i64_lt_s();
        i64_lt_u();
        i64_mul();
        i64_ne();
        i64_or();
        i64_rem_s();
        i64_rem_u();
        i64_rotl();
        i64_shl();
        i64_shr_s();
        i64_shr_u();
        i64_sub();
        i64_trunc_f64_s();
        i64_xor();
        f64_const(value: Ieee64);
        f64_abs();
        f64_add();
        f64_ceil();
        f64_convert_i32_s();
        f64_convert_i64_s();
        f64_convert_i64_u();
        f64_copysign();
        f64_div();
        f64_eq();
        f64_floor();
        f64_ge();
        f64_gt();
        f64_le();
        f64_lt();
        f64_ne();
        f64_nearest();
        f64_mul();
        f64_neg();
        f64_sqrt();
        f64_sub();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[should_panic(expected = "a temporary that the code uses")]
    fn a_temporary_goes_back_once() {
        let mut f = FuncState::new(0);
        let temp = f.temp(ValType::I32);
        f.free(temp);
        f.free(temp);
    }
}
