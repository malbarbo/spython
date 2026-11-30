//! The format mini-language, which `format`, an f-string and `str.format`
//! take. As in CPython, the format is a `str` that `format.py` of the
//! prelude reads each time the program formats a value, and the lowering
//! picks the function for the type of the value.

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};

use super::class::{generated_call, param, switch};
use super::expr::{joined, new_str, push_literal};
use super::prelude::{PRIMITIVES, primitive_tests};
use super::{Error, Held, Lowering, expr_shape, read_held, unsupported};
use crate::ir::{ClassId, Expr, FuncId, Rep, Site, Stmt};

impl Lowering<'_, '_> {
    /// `format(value)` or `format(value, format_spec)`.
    pub(super) fn format_call(&self, call: &ast::ExprCall) -> Result<Expr, Error> {
        let ([value, spec @ ..], []) = (&*call.arguments.args, &*call.arguments.keywords) else {
            return Err(unsupported(call, "this call of format"));
        };
        let lowered = self.expr(value)?;
        let spec = match spec {
            [] => Expr::Str(String::new()),
            [spec] => self.expr(spec)?,
            _ => return Err(unsupported(call, "this call of format")),
        };
        if spec.rep() != Rep::Str {
            return Err(unsupported(call, "a format that is not a str"));
        }
        let empty = matches!(&spec, Expr::Str(text) if text.is_empty());
        let (rep, site) = (lowered.rep(), self.site(call.range()));
        let format = self.format_of(value, lowered, spec, call.range())?;
        Ok(if empty && rep == Rep::Str {
            new_str(format, site)
        } else {
            format
        })
    }

    /// The `format` of `lowered`, the value of `node`, with `spec`, a
    /// `str`. The call covers `range`.
    pub(super) fn format_of(
        &self,
        node: &ast::Expr,
        lowered: Expr,
        spec: Expr,
        range: TextRange,
    ) -> Result<Expr, Error> {
        let empty = matches!(&spec, Expr::Str(text) if text.is_empty());
        let rep = lowered.rep();
        // An empty format gives the `str` of a value without a
        // `__format__` of the program.
        if empty && !self.has_format(node, rep) {
            return self.str_of(lowered, node, range);
        }
        let site = self.site(range);
        if let Some(name) = primitive_format(rep) {
            return self.prelude_call_at("format", name, vec![lowered, spec], site);
        }
        match rep {
            Rep::None => Ok(Expr::after(lowered, self.none_format(spec, site)?)),
            Rep::Object(class) => Ok(generated_call(
                self.class_format(class),
                vec![lowered, spec],
                Rep::Str,
                site,
            )),
            Rep::Uniform => {
                let shape = expr_shape(self.model(), node);
                let classes = move |this: &Self| this.uniform_classes(shape.clone(), |_| true);
                let (found, any) = self.reading_classes(|| classes(self));
                if any {
                    return self.late_call(
                        &range,
                        (vec![lowered, spec], Rep::Str, site),
                        (found, any),
                        classes,
                        move |this, classes| this.union_format_body(rep, classes),
                    );
                }
                let func = self.union_format(rep, found)?;
                Ok(generated_call(func, vec![lowered, spec], Rep::Str, site))
            }
            Rep::ObjectOrNone(_) | Rep::StrOrNone => {
                let func = self.union_format(rep, Vec::new())?;
                Ok(generated_call(func, vec![lowered, spec], Rep::Str, site))
            }
            _ => Err(unsupported(node, "a format of this type")),
        }
    }

    /// Returns `true` if a value of `rep`, the value of `node`, may be an
    /// object of a class with a `__format__` of the program, `false`
    /// otherwise.
    fn has_format(&self, node: &ast::Expr, rep: Rep) -> bool {
        self.classes_of(rep, || expr_shape(self.model(), node))
            .into_iter()
            .any(|class| self.method(class, "__format__").is_some())
    }

    /// The `format` of `None` with `spec`, which the `__format__` of
    /// `object` takes only when it is empty.
    fn none_format(&self, spec: Expr, site: Site) -> Result<Expr, Error> {
        let check = self.prelude_call_at(
            "format",
            "format_object",
            vec![Expr::Str("NoneType".to_owned()), spec],
            site,
        )?;
        Ok(Expr::after(check, Expr::Str("None".to_owned())))
    }

    /// The function that gives the `format` of a value of `rep`, a union
    /// that may be an object of each class of `classes`, with a format. It
    /// tests the type of the value when it runs.
    fn union_format(&self, rep: Rep, classes: Vec<ClassId>) -> Result<FuncId, Error> {
        let key = (rep, classes);
        if let Some(&func) = self.classes.borrow().union_formats.get(&key) {
            return Ok(func);
        }
        let body = self.union_format_body(rep, key.1.clone())?;
        let func = self.generated(vec![rep, Rep::Str], Rep::Str, body);
        self.classes.borrow_mut().union_formats.insert(key, func);
        Ok(func)
    }

    /// The code of [`Self::union_format`].
    fn union_format_body(&self, rep: Rep, classes: Vec<ClassId>) -> Result<Vec<Stmt>, Error> {
        // The call gives the site, so each union of the same classes
        // shares the function.
        let site = Site::NONE;
        let value = || param(0, rep);
        let spec = || param(1, Rep::Str);
        let mut body = vec![Stmt::If {
            cond: Expr::IsNone(Box::new(value())),
            then: vec![Stmt::Return(Some(self.none_format(spec(), site)?))],
            else_: Vec::new(),
        }];
        match rep {
            Rep::StrOrNone => {
                let s = Expr::Narrow {
                    value: Box::new(value()),
                    rep: Rep::Str,
                };
                let text = self.prelude_call_at("format", "format_str", vec![s, spec()], site)?;
                body.push(Stmt::Return(Some(text)));
            }
            Rep::ObjectOrNone(class) => {
                let object = Expr::Narrow {
                    value: Box::new(value()),
                    rep: Rep::Object(class),
                };
                let text = generated_call(
                    self.class_format(class),
                    vec![object, spec()],
                    Rep::Str,
                    site,
                );
                body.push(Stmt::Return(Some(text)));
            }
            _ => {
                let arms = (classes.iter()).map(|&class| (class, self.class_format(class)));
                body.push(switch(value, arms, |func, object| {
                    let text = generated_call(func, vec![object, spec()], Rep::Str, site);
                    vec![Stmt::Return(Some(text))]
                }));
                let mut texts = Vec::new();
                for primitive in PRIMITIVES {
                    let narrowed = Expr::Narrow {
                        value: Box::new(value()),
                        rep: primitive,
                    };
                    let name = primitive_format(primitive).expect("a builtin type");
                    texts.push(self.prelude_call_at(
                        "format",
                        name,
                        vec![narrowed, spec()],
                        site,
                    )?);
                }
                let mut texts = texts.into_iter();
                body.extend(primitive_tests(value, |_| vec![Stmt::Return(texts.next())]));
                body.push(Stmt::Unreachable);
            }
        }
        Ok(body)
    }
}

/// The arguments of a call of `str.format`, each held in a variable, which
/// is `None` for the value `None`.
struct Args<'n> {
    positional: Vec<(Held, &'n ast::Expr)>,
    keywords: Vec<(&'n str, Held, &'n ast::Expr)>,
}

/// The argument of a field and its node, or the function of `format.py`
/// that raises the error of a field without one, with its text.
type Found<'n> = Result<(Expr, &'n ast::Expr), (&'static str, String)>;

/// How the fields of a template of `str.format` find their arguments,
/// which the first field with a number or without a name decides.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Numbering {
    Undecided,
    /// The fields without a name take the arguments in order, and `next`
    /// is the index of the next one.
    Automatic {
        next: usize,
    },
    Manual,
}

/// What a template gives where a field ends: more of the template, or an
/// error that ends the call.
enum Next {
    Continue,
    Stop,
}

impl<'n> Lowering<'_, '_> {
    /// The call `template.format(...)` of a literal `template`. Each
    /// argument runs once, in order, and then the parts of the template
    /// run from left to right, as `build_string` of CPython writes them. A
    /// template that CPython does not read raises its error at the field
    /// where CPython finds it.
    pub(super) fn str_format(
        &self,
        call: &'n ast::ExprCall,
        template: &ast::ExprStringLiteral,
    ) -> Result<Expr, Error> {
        let text = template.value.to_str();
        self.check_surrogate(template, text)?;
        let mut stmts = Vec::new();
        let hold = |stmts: &mut Vec<Stmt>, node: &ast::Expr| -> Result<Held, Error> {
            let value = self.expr(node)?;
            Ok(self.hold_value(stmts, value))
        };
        let mut positional = Vec::new();
        for arg in &call.arguments.args {
            if arg.is_starred_expr() {
                return Err(unsupported(call, "this call of str.format"));
            }
            positional.push((hold(&mut stmts, arg)?, arg));
        }
        let mut keywords = Vec::new();
        for keyword in &call.arguments.keywords {
            let Some(name) = &keyword.arg else {
                return Err(unsupported(call, "this call of str.format"));
            };
            keywords.push((
                name.as_str(),
                hold(&mut stmts, &keyword.value)?,
                &keyword.value,
            ));
        }
        let args = Args {
            positional,
            keywords,
        };
        let site = self.site(call.range());
        let chars: Vec<char> = text.chars().collect();
        let mut parts = Vec::new();
        let mut numbering = Numbering::Undecided;
        self.template(call, &chars, 2, &args, &mut numbering, &mut parts)?;
        Ok(Expr::Block {
            stmts,
            value: Box::new(new_str(joined(parts, site), site)),
        })
    }

    /// Pushes to `parts` the parts of `text`, a template or the format of
    /// a field of one, as `build_string` of CPython reads it with
    /// `depth` levels of fields left, and returns whether the template
    /// goes on after it.
    fn template(
        &self,
        call: &ast::ExprCall,
        text: &[char],
        depth: u32,
        args: &Args,
        numbering: &mut Numbering,
        parts: &mut Vec<Expr>,
    ) -> Result<Next, Error> {
        let site = self.site(call.range());
        let fail = |parts: &mut Vec<Expr>, text: &str| {
            self.template_fail(parts, "template_error", text, site)
        };
        if depth == 0 {
            return fail(parts, "Max string recursion exceeded");
        }
        let mut i = 0;
        while i < text.len() {
            // The literal up to the first brace, as `MarkupIterator_next`
            // reads it.
            let start = i;
            let mut brace = None;
            while let Some(&c) = text.get(i) {
                i += 1;
                if c == '{' || c == '}' {
                    brace = Some(c);
                    break;
                }
            }
            let at_end = i >= text.len();
            let mut end = i;
            if brace == Some('}') && (at_end || text.get(i) != Some(&'}')) {
                return fail(parts, "Single '}' encountered in format string");
            }
            if at_end && brace == Some('{') {
                return fail(parts, "Single '{' encountered in format string");
            }
            let mut field = brace.is_some();
            if !at_end && brace.is_some() {
                if text.get(i) == brace.as_ref() {
                    // A doubled brace is one brace of the literal.
                    i += 1;
                    field = false;
                } else {
                    end -= 1;
                }
            }
            let literal: String = text.get(start..end).unwrap_or_default().iter().collect();
            push_literal(parts, &literal);
            if !field {
                continue;
            }
            match self.field(call, text, &mut i, depth, args, numbering, parts)? {
                Next::Continue => {}
                Next::Stop => return Ok(Next::Stop),
            }
        }
        Ok(Next::Continue)
    }

    /// Pushes to `parts` the text of the field of `text` that starts at
    /// `i`, after its brace, as `parse_field` and `output_markup` of
    /// CPython read and write it, and moves `i` past the field.
    #[allow(clippy::too_many_arguments)]
    fn field(
        &self,
        call: &ast::ExprCall,
        text: &[char],
        i: &mut usize,
        depth: u32,
        args: &Args,
        numbering: &mut Numbering,
        parts: &mut Vec<Expr>,
    ) -> Result<Next, Error> {
        let site = self.site(call.range());
        let fail = |parts: &mut Vec<Expr>, function: &str, text: &str| {
            self.template_fail(parts, function, text, site)
        };
        let name_start = *i;
        let mut stop = None;
        while let Some(&c) = text.get(*i) {
            *i += 1;
            match c {
                '{' => return fail(parts, "template_error", "unexpected '{' in field name"),
                '[' => {
                    while text.get(*i).is_some_and(|&c| c != ']') {
                        *i += 1;
                    }
                }
                '}' | ':' | '!' => {
                    stop = Some(c);
                    break;
                }
                _ => {}
            }
        }
        let name: String = text
            .get(name_start..i.saturating_sub(1))
            .unwrap_or_default()
            .iter()
            .collect();
        let mut conversion = None;
        let mut spec: &[char] = &[];
        if stop == Some('!') || stop == Some(':') {
            let mut has_spec = true;
            if stop == Some('!') {
                let Some(&c) = text.get(*i) else {
                    return fail(
                        parts,
                        "template_error",
                        "end of string while looking for conversion specifier",
                    );
                };
                *i += 1;
                conversion = Some(c);
                if let Some(&c) = text.get(*i) {
                    *i += 1;
                    if c == '}' {
                        has_spec = false;
                    } else if c != ':' {
                        return fail(
                            parts,
                            "template_error",
                            "expected ':' after conversion specifier",
                        );
                    }
                }
            }
            if has_spec {
                let spec_start = *i;
                let mut count = 1;
                loop {
                    let Some(&c) = text.get(*i) else {
                        return fail(parts, "template_error", "unmatched '{' in format spec");
                    };
                    *i += 1;
                    if c == '{' {
                        count += 1;
                    } else if c == '}' {
                        count -= 1;
                        if count == 0 {
                            break;
                        }
                    }
                }
                spec = text.get(spec_start..*i - 1).unwrap_or_default();
            }
        } else if stop != Some('}') {
            return fail(parts, "template_error", "expected '}' before end of string");
        }
        // The argument of the field, as `get_field_object` finds it.
        if name.contains(['.', '[']) {
            return Err(unsupported(
                call,
                "a field of str.format with an attribute or an index",
            ));
        }
        let (value, node) = match self.field_arg(call, &name, args, numbering)? {
            Ok(arg) => arg,
            Err((function, text)) => return fail(parts, function, &text),
        };
        let range = call.range();
        let value = match conversion {
            None => value,
            Some('s') => self.str_of(value, node, range)?,
            Some('r') => self.repr_of(value, node, range)?,
            Some('a') => {
                let repr = self.repr_of(value, node, range)?;
                self.prelude_call_at("builtins", "ascii_of", vec![repr], site)?
            }
            Some(c) => {
                let text = if c > ' ' && c < '\u{7f}' {
                    format!("Unknown conversion specifier {c}")
                } else {
                    format!("Unknown conversion specifier \\x{:x}", u32::from(c))
                };
                return fail(parts, "template_error", &text);
            }
        };
        // Only a format with a field is a template of its own.
        if !spec.contains(&'{') {
            let spec = Expr::Str(spec.iter().collect());
            parts.push(self.format_of(node, value, spec, range)?);
            return Ok(Next::Continue);
        }
        let mut spec_parts = Vec::new();
        if let Next::Stop =
            self.template(call, spec, depth - 1, args, numbering, &mut spec_parts)?
        {
            // The error of the format ends the template.
            parts.push(Expr::after(value, joined(spec_parts, site)));
            return Ok(Next::Stop);
        }
        let spec = joined(spec_parts, site);
        parts.push(self.format_of(node, value, spec, range)?);
        Ok(Next::Continue)
    }

    /// Pushes to `parts` the call of `function` of `format.py`, which
    /// raises the error of a template with `text`, and ends the call.
    fn template_fail(
        &self,
        parts: &mut Vec<Expr>,
        function: &str,
        text: &str,
        site: Site,
    ) -> Result<Next, Error> {
        let error =
            self.prelude_call_at("format", function, vec![Expr::Str(text.to_owned())], site)?;
        parts.push(error);
        Ok(Next::Stop)
    }

    /// The argument of the field `name`, as `field_name_split` and
    /// `get_field_object` of CPython find it.
    fn field_arg(
        &self,
        call: &ast::ExprCall,
        name: &str,
        args: &Args<'n>,
        numbering: &mut Numbering,
    ) -> Result<Found<'n>, Error> {
        let index = if name.is_empty() {
            if *numbering == Numbering::Undecided {
                *numbering = Numbering::Automatic { next: 0 };
            }
            let Numbering::Automatic { next } = numbering else {
                return Ok(Err((
                    "template_error",
                    "cannot switch from manual field specification to automatic field numbering"
                        .to_owned(),
                )));
            };
            *next += 1;
            *next - 1
        } else if name.chars().all(|c| c.is_ascii_digit()) {
            let digits = name.trim_start_matches('0');
            let digits = if digits.is_empty() { "0" } else { digits };
            // `get_integer` of CPython reads at most a `Py_ssize_t`.
            let Some(index) = digits
                .parse::<i64>()
                .ok()
                .and_then(|index| usize::try_from(index).ok())
            else {
                return Ok(Err((
                    "template_error",
                    "Too many decimal digits in format string".to_owned(),
                )));
            };
            if *numbering == Numbering::Undecided {
                *numbering = Numbering::Manual;
            }
            if *numbering != Numbering::Manual {
                return Ok(Err((
                    "template_error",
                    "cannot switch from automatic field numbering to manual field specification"
                        .to_owned(),
                )));
            }
            index
        } else {
            if let Some((_, value, node)) = args.keywords.iter().find(|(key, ..)| *key == name) {
                return Ok(Ok((read_held(*value), *node)));
            }
            // A name of the program is an identifier, which starts with no
            // digit, but a name of digits of another script is a number.
            if name.chars().all(|c| c.is_ascii_digit() || !c.is_ascii()) {
                return Err(unsupported(
                    call,
                    "a field of str.format whose name may be a number",
                ));
            }
            return Ok(Err(("missing_key", name.to_owned())));
        };
        Ok(match args.positional.get(index) {
            Some((value, node)) => Ok((read_held(*value), *node)),
            None => Err(("missing_index", index.to_string())),
        })
    }
}

/// The function of `format.py` that formats a value of `rep`, a builtin
/// type, and `None` for the other reps.
fn primitive_format(rep: Rep) -> Option<&'static str> {
    match rep {
        Rep::Int => Some("format_int"),
        Rep::Float => Some("format_float"),
        Rep::Bool => Some("format_bool"),
        Rep::Str => Some("format_str"),
        _ => None,
    }
}
