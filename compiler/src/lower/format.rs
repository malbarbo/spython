//! The format mini-language, which `format`, an f-string and `str.format`
//! take. As in CPython, the format is a `str` that `format.py` of the
//! prelude reads each time the program formats a value, and the lowering
//! picks the function for the type of the value.

use ruff_python_ast as ast;
use ruff_text_size::{Ranged, TextRange};

use super::build::{generated_call, param, read_held, switch};
use super::class_test::{PRIMITIVES, primitive_tests};
use super::expr::plain;
use super::{Error, Held, Lowering, expr_shape, unsupported};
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
        self.format_lowered(lowered, value, spec, call.range())
    }

    /// The `format` of `lowered`, the value of `node`, with `spec`, a
    /// `str`. The call covers `range`.
    pub(super) fn format_lowered(
        &self,
        lowered: Expr,
        node: &ast::Expr,
        spec: Expr,
        range: TextRange,
    ) -> Result<Expr, Error> {
        let empty = matches!(&spec, Expr::Str(text) if text.is_empty());
        let rep = lowered.rep();
        // An empty format gives the `str` of a value without a
        // `__format__` of the program.
        if empty && !self.has_format(node, rep) {
            return self.str_lowered(lowered, node, range);
        }
        let site = self.site(range);
        if let Some(name) = primitive_format(rep) {
            return self.prelude_call_exact_at(("format", name), vec![lowered, spec], site);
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
            _ => Err(self.unsupported_type(node, "a format of this type")),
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
        let check = self.prelude_call_exact_at(
            ("format", "format_object"),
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
        let site = Site::Caller;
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
                let text =
                    self.prelude_call_exact_at(("format", "format_str"), vec![s, spec()], site)?;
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
                    texts.push(self.prelude_call_exact_at(
                        ("format", name),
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

    /// Refuses the text `value` of the literal `node` when it may hold a
    /// surrogate. The parser reads the escape of a lone surrogate, as in
    /// "\ud800", as U+FFFD. Python keeps the surrogate, and printing it
    /// raises UnicodeEncodeError.
    pub(super) fn check_surrogate(&self, node: &impl Ranged, value: &str) -> Result<(), Error> {
        let source = self
            .source()
            .get(std::ops::Range::<usize>::from(node.range()));
        if value.contains('\u{fffd}') && source.is_none_or(has_surrogate_escape) {
            return Err(unsupported(node, "a str with the escape of a surrogate"));
        }
        Ok(())
    }

    /// An f-string.
    pub(super) fn fstring(&self, node: &ast::ExprFString) -> Result<Expr, Error> {
        let mut parts: Vec<Expr> = Vec::new();
        for part in &node.value {
            match part {
                ast::FStringPartRef::Literal(s) => {
                    self.check_surrogate(node, &s.value)?;
                    push_literal(&mut parts, &s.value);
                }
                ast::FStringPartRef::FString(f) => {
                    self.fstring_elements(node, &f.elements, &mut parts)?
                }
            }
        }
        let site = self.site(node.range());
        Ok(joined(parts, site))
    }

    /// Pushes to `parts` the text of each of `elements`, the literals and
    /// the replacement fields of an f-string or of its format.
    fn fstring_elements(
        &self,
        node: &ast::ExprFString,
        elements: &ast::InterpolatedStringElements,
        parts: &mut Vec<Expr>,
    ) -> Result<(), Error> {
        for element in elements {
            match element {
                ast::InterpolatedStringElement::Literal(l) => {
                    self.check_surrogate(node, &l.value)?;
                    push_literal(parts, &l.value);
                }
                ast::InterpolatedStringElement::Interpolation(field) => {
                    if let Some(debug) = &field.debug_text {
                        push_literal(parts, debug.as_str());
                    }
                    match self.replacement(node, field)? {
                        Expr::Str(text) => push_literal(parts, &text),
                        value => parts.push(value),
                    }
                }
            }
        }
        Ok(())
    }

    /// The text of `field`, a replacement field of an f-string. The
    /// conversion runs before the fields of the format, and `=` without a
    /// conversion and a format asks for the `repr`.
    fn replacement(
        &self,
        node: &ast::ExprFString,
        field: &ast::InterpolatedElement,
    ) -> Result<Expr, Error> {
        let mut value = self.expr(&field.expression)?;
        let conversion = match field.conversion {
            ast::ConversionFlag::None
                if field.debug_text.is_some() && field.format_spec.is_none() =>
            {
                ast::ConversionFlag::Repr
            }
            conversion => conversion,
        };
        match conversion {
            ast::ConversionFlag::None => {}
            ast::ConversionFlag::Str => {
                value = self.str_lowered(value, &field.expression, field.range())?;
            }
            ast::ConversionFlag::Repr => {
                value = self.repr_lowered(value, &field.expression, field.range())?;
            }
            ast::ConversionFlag::Ascii => {
                let repr = self.repr_lowered(value, &field.expression, field.range())?;
                value = self.prelude_call_exact_at(
                    ("builtins", "ascii_of"),
                    vec![repr],
                    self.site(field.range()),
                )?;
            }
        }
        let spec = match &field.format_spec {
            Some(spec) => {
                let mut parts = Vec::new();
                self.fstring_elements(node, &spec.elements, &mut parts)?;
                joined(parts, self.site(spec.range()))
            }
            None => Expr::Str(String::new()),
        };
        self.format_lowered(value, &field.expression, spec, field.range())
    }

    /// The `str` of `lowered`, the value of `node`. The conversion covers
    /// `range`.
    pub(super) fn str_lowered(
        &self,
        lowered: Expr,
        node: &ast::Expr,
        range: TextRange,
    ) -> Result<Expr, Error> {
        let lowered = self.as_seen(lowered);
        match lowered.rep() {
            Rep::Str => Ok(plain(lowered)),
            Rep::Int | Rep::Float | Rep::Bool => Ok(Expr::StrOf {
                operand: Box::new(lowered),
                site: self.site(range),
            }),
            Rep::None | Rep::StrOrNone => {
                let value = self.coerce(lowered, Rep::StrOrNone).expect("a str or None");
                self.prelude_call_exact_at(("str", "str_or_none"), vec![value], self.site(range))
            }
            Rep::I64 | Rep::I32 | Rep::Array(_) => {
                Err(self.unsupported_type(node, "str of this type"))
            }
            Rep::Func(_) if !self.is_builtin_func(node) => {
                Err(unsupported(node, "str of a function"))
            }
            Rep::Func(_) => self.repr_at(lowered, self.site(range)),
            Rep::Uniform => {
                let shape = self.uniform_shape(node, range)?;
                for class in self.str_classes_in(shape) {
                    self.class_str_or_repr(class, false);
                }
                Ok(Expr::UniformStr {
                    value: Box::new(lowered),
                    site: self.site(range),
                })
            }
            // The `str` of a list is its `repr`.
            rep if self.list_or_none(rep).is_some() => self.repr_lowered(lowered, node, range),
            Rep::Object(_) | Rep::ObjectOrNone(_) => {
                self.shape_without_function(node, range, false)?;
                let func = self
                    .object_str(lowered.rep())?
                    .expect("the str of an object");
                Ok(generated_call(
                    func,
                    vec![lowered],
                    Rep::Str,
                    self.site(range),
                ))
            }
        }
    }

    /// The function that gives the `str` of a value of `rep`, for an object
    /// or an object or `None`, and `None` for the other reps. An object may
    /// be null.
    pub(super) fn object_str(&self, rep: Rep) -> Result<Option<FuncId>, Error> {
        match rep {
            Rep::Object(class) | Rep::ObjectOrNone(class) => {
                self.or_none_str_or_repr(class, false).map(Some)
            }
            _ => Ok(None),
        }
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
            value: Box::new(joined(parts, site)),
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
            Some('s') => self.str_lowered(value, node, range)?,
            Some('r') => self.repr_lowered(value, node, range)?,
            Some('a') => {
                let repr = self.repr_lowered(value, node, range)?;
                self.prelude_call_exact_at(("builtins", "ascii_of"), vec![repr], site)?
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
            parts.push(self.format_lowered(value, node, spec, range)?);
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
        parts.push(self.format_lowered(value, node, spec, range)?);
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
        let error = self.prelude_call_exact_at(
            ("format", function),
            vec![Expr::Str(text.to_owned())],
            site,
        )?;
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

/// Adds `text` to `parts`, joined to the literal at the end of `parts`, as
/// Python joins the literals that come one after the other.
pub(super) fn push_literal(parts: &mut Vec<Expr>, text: &str) {
    match parts.last_mut() {
        Some(Expr::Str(last)) => last.push_str(text),
        _ => parts.push(Expr::Str(text.to_owned())),
    }
}

/// The `str` that `parts` give together, which may raise at `site`. An
/// empty literal adds nothing, and a join of more than one part makes a new
/// `str`, so each part goes without [`Expr::Plain`]. A part alone
/// is the result, as a field alone is in CPython.
pub(super) fn joined(mut parts: Vec<Expr>, site: Site) -> Expr {
    parts.retain(|part| !matches!(part, Expr::Str(text) if text.is_empty()));
    if parts.len() > 1 {
        let parts = (parts.into_iter())
            .map(|part| match part {
                Expr::Plain(value) => *value,
                part => part,
            })
            .collect();
        return Expr::Join { parts, site };
    }
    parts.pop().unwrap_or_else(|| Expr::Str(String::new()))
}

/// Returns `true` if `source`, the code of a literal, has the escape of a
/// surrogate, from `\ud800` to `\udfff` or the same with `\U`, `false`
/// otherwise.
fn has_surrogate_escape(source: &str) -> bool {
    let mut chars = source.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            continue;
        }
        let digits = match chars.next() {
            Some('u') => 4,
            Some('U') => 8,
            _ => continue,
        };
        let hex: String = chars.clone().take(digits).collect();
        if u32::from_str_radix(&hex, 16).is_ok_and(|code| (0xd800..=0xdfff).contains(&code)) {
            return true;
        }
    }
    false
}
