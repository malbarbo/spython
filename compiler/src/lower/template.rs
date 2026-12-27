//! The reader of the template of `str.format`, as `MarkupIterator_next` and
//! `parse_field` of CPython read it.

/// A part of a template.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Piece {
    Literal(String),
    Field(Field),
}

/// A field of a template, as `{name!conversion:spec}`.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Field {
    /// The text that finds the argument, with its attributes and indices.
    pub name: String,
    pub conversion: Option<char>,
    /// The format, which is a template of its own when it has a field.
    pub spec: String,
}

/// The parts of `text`, up to the error that CPython raises when it reads
/// the text after them, which comes with its message.
pub(super) fn read_template(text: &str) -> (Vec<Piece>, Option<&'static str>) {
    let mut reader = Reader {
        text: text.chars().collect(),
        at: 0,
    };
    let mut pieces = Vec::new();
    let error = reader.pieces(&mut pieces).err();
    (pieces, error)
}

struct Reader {
    text: Vec<char>,
    /// The index of the next character.
    at: usize,
}

impl Reader {
    fn peek(&self) -> Option<char> {
        self.text.get(self.at).copied()
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += 1;
        Some(c)
    }

    /// The text from `start` to the character before the last one read.
    fn since(&self, start: usize) -> String {
        (self.text.get(start..self.at - 1).unwrap_or_default().iter()).collect()
    }

    fn pieces(&mut self, pieces: &mut Vec<Piece>) -> Result<(), &'static str> {
        let mut literal = String::new();
        while let Some(c) = self.next() {
            match c {
                // A doubled brace is one brace of the literal.
                '{' | '}' if self.peek() == Some(c) => {
                    self.at += 1;
                    literal.push(c);
                }
                '}' => return Err("Single '}' encountered in format string"),
                '{' if self.peek().is_none() => {
                    return Err("Single '{' encountered in format string");
                }
                '{' => {
                    let field = self.field()?;
                    if !literal.is_empty() {
                        pieces.push(Piece::Literal(std::mem::take(&mut literal)));
                    }
                    pieces.push(Piece::Field(field));
                }
                c => literal.push(c),
            }
        }
        if !literal.is_empty() {
            pieces.push(Piece::Literal(literal));
        }
        Ok(())
    }

    /// The field after its brace, up to the brace that closes it.
    fn field(&mut self) -> Result<Field, &'static str> {
        let start = self.at;
        let stop = loop {
            match self.next() {
                None => return Err("expected '}' before end of string"),
                Some('{') => return Err("unexpected '{' in field name"),
                Some('[') => {
                    while self.peek().is_some_and(|c| c != ']') {
                        self.at += 1;
                    }
                }
                Some(c @ ('}' | ':' | '!')) => break c,
                Some(_) => {}
            }
        };
        let name = self.since(start);
        let mut conversion = None;
        if stop == '!' {
            let Some(c) = self.next() else {
                return Err("end of string while looking for conversion specifier");
            };
            conversion = Some(c);
        }
        let spec = match (stop, conversion) {
            ('}', _) => String::new(),
            (_, None) => self.spec()?,
            (_, Some(_)) => match self.next() {
                Some('}') => String::new(),
                None | Some(':') => self.spec()?,
                Some(_) => return Err("expected ':' after conversion specifier"),
            },
        };
        Ok(Field {
            name,
            conversion,
            spec,
        })
    }

    /// The format of a field, up to the brace that closes the field.
    fn spec(&mut self) -> Result<String, &'static str> {
        let start = self.at;
        let mut open = 1;
        while open > 0 {
            match self.next() {
                None => return Err("unmatched '{' in format spec"),
                Some('{') => open += 1,
                Some('}') => open -= 1,
                Some(_) => {}
            }
        }
        Ok(self.since(start))
    }
}

#[cfg(test)]
mod tests {
    use super::{Piece, read_template};
    use crate::cpython::run_python;

    /// The characters that a reader tells apart, and one that it does not.
    const ALPHABET: [char; 7] = ['{', '}', '!', ':', '[', ']', 'a'];

    /// Every text of up to six characters of [`ALPHABET`].
    fn texts() -> Vec<String> {
        let mut all = vec![String::new()];
        let mut last = all.clone();
        for _ in 0..6 {
            last = (last.iter())
                .flat_map(|text| ALPHABET.map(|c| format!("{text}{c}")))
                .collect();
            all.extend(last.iter().cloned());
        }
        all
    }

    /// The parts and the error of `text` in the form that the script of
    /// CPython writes.
    fn line(text: &str) -> String {
        let (pieces, error) = read_template(text);
        let mut line = String::new();
        for piece in pieces {
            line += &match piece {
                Piece::Literal(text) => format!("L{text}\t"),
                Piece::Field(field) => {
                    let conversion = field.conversion.map(String::from).unwrap_or_default();
                    format!("F{}\t{conversion}\t{}\t", field.name, field.spec)
                }
            };
        }
        line + error.unwrap_or("ok")
    }

    #[test]
    fn a_template_has_the_parts_of_cpython() {
        let script = r"
import itertools
from _string import formatter_parser

def line(text):
    out = ''
    literal = ''
    try:
        for text, name, spec, conversion in formatter_parser(text):
            literal += text
            if name is not None:
                if literal:
                    out += f'L{literal}\t'
                    literal = ''
                out += f'F{name}\t{conversion or str()}\t{spec}\t'
    except ValueError as e:
        return out + str(e)
    if literal:
        out += f'L{literal}\t'
    return out + 'ok'

for n in range(7):
    for text in itertools.product('{}!:[]a', repeat=n):
        print(line(''.join(text)))
";
        let output = run_python(["-c", script]);
        let theirs: Vec<&str> = output.lines().collect();
        let texts = texts();
        assert_eq!(texts.len(), theirs.len());
        for (text, theirs) in texts.iter().zip(theirs) {
            assert_eq!(line(text), theirs, "{text:?}");
        }
    }
}
