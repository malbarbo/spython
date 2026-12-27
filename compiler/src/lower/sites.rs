//! The sites of the code: the line and the marks that a traceback shows for each
//! instruction that may raise.

use std::collections::{HashMap, HashSet};

use ruff_python_ast as ast;
use ruff_python_ast::visitor::{Visitor, walk_expr, walk_stmt};
use ruff_text_size::{Ranged, TextRange, TextSize};

use super::doctest::DoctestScope;
use super::prelude_frame::PreludeFrame;
use super::scope::Scope;
use super::{Lowering, flow};
use crate::cpython::traceback::{self, FileLines};
use crate::ir::{Site, SiteFrame, SiteId};

/// The file, the function and the range of a site.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct SiteKey {
    pub(super) path: String,
    pub(super) name: String,
    pub(super) range: TextRange,
}

impl Lowering<'_, '_> {
    /// The site of the instructions at `range`, in the code that the
    /// lowering is in.
    pub(super) fn site(&self, range: TextRange) -> Site {
        if self.in_prelude() {
            self.context.raises.set(true);
            let scope = self.context.scope.borrow();
            // The code of a module of the prelude, with the bodies of its
            // classes, runs when the program starts and raises nothing.
            let Some(scope) = scope.as_ref().filter(|scope| scope.class.is_none()) else {
                return Site::Never;
            };
            return match &scope.frame {
                Some(PreludeFrame {
                    call: Some((call, site)),
                    ..
                }) if range == *call => *site,
                Some(frame) => frame.site,
                None => Site::Caller,
            };
        }
        let (key, number) = self.site_key(range);
        if let Some(site) = self.known_sites.borrow().get(&key) {
            return *site;
        }
        let site = self.new_site(&key, number, "");
        self.known_sites.borrow_mut().insert(key, site);
        site
    }

    /// Runs `f`, where the frame of the code that the lowering is in comes
    /// with the frames `after` for the instruction at `range`, as the frames
    /// of the standard library between a call and the function that it runs.
    pub(super) fn with_frames<T>(&self, range: TextRange, after: &str, f: impl FnOnce() -> T) -> T {
        let (key, number) = self.site_key(range);
        let site = self.new_site(&key, number, after);
        let known = self.known_sites.borrow_mut().insert(key.clone(), site);
        let value = f();
        let mut sites = self.known_sites.borrow_mut();
        match known {
            Some(known) => sites.insert(key, known),
            None => sites.remove(&key),
        };
        value
    }

    /// The file, the function and the range that CPython shows for the
    /// instructions at `range`, in the code that the lowering is in, with the
    /// number of the line.
    pub(super) fn site_key(&self, range: TextRange) -> (SiteKey, usize) {
        let unit = self.context.unit.get();
        let range = unit.attr_ranges.get(&range).copied().unwrap_or(range);
        let number = traceback::line(&unit.lines, range);
        let (path, name, number) = match self.context.scope.borrow().as_ref() {
            None => (unit.path.to_owned(), "<module>".to_owned(), number),
            // The code of an example is a file of its own, as in the
            // `doctest` of CPython.
            Some(Scope {
                doctest:
                    Some(DoctestScope {
                        owner,
                        example: Some((index, first)),
                    }),
                ..
            }) => (
                format!("<doctest {owner}[{index}]>"),
                "<module>".to_owned(),
                number + 1 - first,
            ),
            Some(scope) => (unit.path.to_owned(), scope.name.clone(), number),
        };
        (SiteKey { path, name, range }, number)
    }

    /// A new site for `key`, which [`Self::site_key`] gives with `number`,
    /// whose frame comes with the frames `after`.
    pub(super) fn new_site(&self, key: &SiteKey, number: usize, after: &str) -> Site {
        let SiteKey { path, name, range } = key;
        let text = traceback::frame(path, name, number, &self.context.unit.get().lines, *range);
        self.add_site(format!("{path}\n{name}"), number, text + after)
    }

    /// A new site for the instruction at `range` in the code of the module,
    /// whose frame comes with the frames `after`, as the frames of the
    /// standard library that a traceback shows after the frame of the
    /// module.
    pub(super) fn site_with(&self, range: TextRange, after: &str) -> Site {
        let unit = self.context.unit.get();
        let number = traceback::line(&unit.lines, range);
        let text = traceback::frame(unit.path, "<module>", number, &unit.lines, range);
        self.add_site(format!("{}\n<module>", unit.path), number, text + after)
    }

    /// A new site with the frame `text`, at the line `number` of the file
    /// and the function that `name` gives.
    pub(super) fn add_site(&self, name: String, number: usize, text: String) -> Site {
        let mut lines = self.lines.borrow_mut();
        let count = u32::try_from(lines.len()).expect("fewer than 2^32 lines");
        let line = *lines.entry((name, number)).or_insert(count);
        let mut sites = self.sites.borrow_mut();
        sites.push(SiteFrame { text, line });
        Site::At(SiteId::new(sites.len() - 1))
    }
}

/// The range that CPython gives to each attribute of `suite` that spans
/// lines, and to each call of a method on such an attribute, by the range
/// of the node. The range starts at the name of the attribute, as
/// `update_start_location_to_match_attr` does. A call of a function of an
/// imported module keeps its range.
pub(super) fn attr_ranges(suite: &[ast::Stmt], lines: &FileLines) -> HashMap<TextRange, TextRange> {
    struct Imports<'a>(HashSet<&'a str>);
    impl<'a> Visitor<'a> for Imports<'a> {
        fn visit_stmt(&mut self, stmt: &'a ast::Stmt) {
            match stmt {
                ast::Stmt::Import(ast::StmtImport { names, .. })
                | ast::Stmt::ImportFrom(ast::StmtImportFrom { names, .. }) => {
                    self.0.extend(names.iter().map(flow::imported_name));
                }
                ast::Stmt::FunctionDef(_) | ast::Stmt::ClassDef(_) => {}
                stmt => walk_stmt(self, stmt),
            }
        }
    }
    struct Ranges<'a, 'b> {
        lines: &'b FileLines<'a>,
        imports: HashSet<&'b str>,
        ranges: HashMap<TextRange, TextRange>,
    }
    impl<'b> Ranges<'_, 'b> {
        fn moved(&self, range: TextRange, attr: &ast::ExprAttribute) -> Option<TextRange> {
            let line = |at: TextSize| traceback::line(self.lines, TextRange::empty(at));
            (line(range.start()) != line(attr.end()))
                .then(|| TextRange::new(attr.attr.start(), range.end()))
        }
    }
    impl<'b> Visitor<'b> for Ranges<'_, 'b> {
        fn visit_expr(&mut self, expr: &'b ast::Expr) {
            match expr {
                ast::Expr::Attribute(attr) => {
                    if let Some(moved) = self.moved(attr.range(), attr) {
                        self.ranges.insert(attr.range(), moved);
                    }
                }
                // CPython calls a method this way only with fewer than 30
                // arguments, none of them `*` or `**`.
                ast::Expr::Call(call) => {
                    if let ast::Expr::Attribute(attr) = &*call.func
                        && !attr
                            .value
                            .as_name_expr()
                            .is_some_and(|name| self.imports.contains(name.id.as_str()))
                        && let args = &call.arguments
                        && args.args.len()
                            + args.keywords.len()
                            + usize::from(!args.keywords.is_empty())
                            < 30
                        && !args.args.iter().any(ast::Expr::is_starred_expr)
                        && args.keywords.iter().all(|keyword| keyword.arg.is_some())
                        && let Some(moved) = self.moved(call.range(), attr)
                    {
                        self.ranges.insert(call.range(), moved);
                    }
                }
                _ => {}
            }
            walk_expr(self, expr);
        }
    }
    let mut imports = Imports(HashSet::new());
    imports.visit_body(suite);
    let mut ranges = Ranges {
        lines,
        imports: imports.0,
        ranges: HashMap::new(),
    };
    ranges.visit_body(suite);
    ranges.ranges
}
