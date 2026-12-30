//! What a program can ask a data class about its fields, and `make_dataclass`, which makes one.
//!
//! Python keeps a table of all fields in each data class. If the program asks for it, the class
//! gets the same table here, with an object of the library for each field.

use super::data::{Attribute, Options};
use super::*;
use crate::texts::{Reader, starts_statement};

/// What Python calls the table.
pub(super) const TABLE: &str = "__dataclass_fields__";

/// What the checker answers, which knows the type of the value. No program can write such names.
const IS_DATA: &str = "is_dataclass()";
const FIELDS: &str = "fields()";

/// `name: InitVar[int]`, which `__init__` takes and only `__post_init__` gets.
pub(super) struct Passed {
    pub class: u32,
    /// How many fields of the class come before it.
    pub before: u32,
    pub param: Param,
}

/// Whether a program asks for the fields of its data classes.
pub(super) fn asks_for_fields(text: &str) -> bool {
    const NAMES: [&str; 3] = ["fields", "is_dataclass", "*"];
    let imports = text.match_indices("dataclasses import ").any(|(at, before)| {
        let rest = &text[at + before.len()..];
        let end = if rest.starts_with('(') { rest.find(')') } else { rest.find('\n') };
        let is_in_name = |c: char| c == '_' || c == '*' || c.is_alphanumeric();
        rest[..end.unwrap_or(rest.len())].split(|c| !is_in_name(c)).any(|word| NAMES.contains(&word))
    });
    imports
        || text.contains(TABLE)
        || text.contains("import dataclasses") && [".fields(", ".is_dataclass("].iter().any(|call| text.contains(call))
}

/// An annotation in the way in which Python writes it again, if it only has simple parts.
pub(super) fn written_again(text: &str) -> Option<String> {
    let (mut again, mut rest) = (String::new(), text.trim());
    // Whether each open bracket is behind a name, and how many commas are in it so far.
    let mut open: Vec<(bool, u32)> = vec![];
    let is_in_name = |c: char| c == '_' || c.is_alphanumeric();
    while let Some(first) = rest.chars().next() {
        let mut end = first.len_utf8();
        let is_start = again.is_empty() || again.ends_with(['[', ' ']);
        match first {
            ' ' | '\n' => {}
            '[' => {
                open.push((!is_start, 0));
                again.push('[');
            }
            ']' => {
                open.pop()?;
                again.push(']');
            }
            ',' => {
                let (is_index, commas) = open.last_mut()?;
                *commas += 1;
                let is_last = rest[1..].trim_start().starts_with(']');
                again += if !is_last { ", " } else { [",", ""][(!*is_index || *commas > 1) as usize] };
            }
            '|' => again += " | ",
            '-' if is_start => again.push('-'),
            '(' if is_start && rest.starts_with("()") => {
                again += "()";
                end = 2;
            }
            '.' if is_start && rest.starts_with("...") => {
                again += "...";
                end = 3;
            }
            '.' if again.ends_with(is_in_name) => again.push('.'),
            '"' | '\'' if is_start || again.ends_with('b') => {
                let inner = rest[1..].split(first).next().filter(|inner| rest.len() > inner.len() + 1)?;
                if inner.contains(['\\', '\n']) {
                    return None;
                }
                let quote = if inner.contains('\'') { '"' } else { '\'' };
                again.extend([quote, quote]);
                again.insert_str(again.len() - 1, inner);
                end = inner.len() + 2;
            }
            _ if first.is_ascii_digit() && (is_start || again.ends_with('-')) => {
                end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
                if first == '0' && end > 1 || rest[end..].starts_with(|c| c == '.' || is_in_name(c)) {
                    return None;
                }
                again += &rest[..end];
            }
            _ if (first == '_' || first.is_alphabetic()) && (is_start || again.ends_with('.')) => {
                end = rest.find(|c: char| !is_in_name(c)).unwrap_or(rest.len());
                if rest[end..].starts_with(['"', '\'']) && &rest[..end] != "b" {
                    return None;
                }
                again += &rest[..end];
            }
            _ => return None,
        }
        rest = &rest[end..];
    }
    open.is_empty().then_some(again)
}

/// What is in an annotation that is only a text.
pub(super) fn in_quotes(text: &str) -> Option<&str> {
    let quote = text.chars().next().filter(|first| matches!(first, '"' | '\''))?;
    let inner = text[1..].strip_suffix(quote)?;
    (!inner.contains([quote, '\\'])).then_some(inner)
}

impl<'a> Parser<'a> {
    fn dataclasses(&self) -> usize {
        self.source.module("dataclasses").expect("it is a part of the library")
    }

    /// `fields(value)` or `is_dataclass(value)`
    pub(super) fn ask_data(&mut self, asked: Helper, args: List, at: u32) -> Result<ExprId> {
        let name = if asked == Helper::Fields { "fields" } else { "is_dataclass" };
        let &[Arg { value, name: None }] = &self.tree.args[args.range()] else {
            let title = format!("`{name}` takes one argument, without a name");
            return Err(Box::new(Diagnostic::new("E0205", title, Span::new(at, self.last), "")));
        };
        if let Expr::Spread(_) = self.tree[value] {
            return unsupported(&format!("`*` in a call of `{name}` is"), self.tree.span(value));
        }
        let table = self.text(TABLE.into(), at);
        if asked == Helper::IsData {
            let callee = self.tree.symbols.known(IS_DATA);
            return Ok(self.call_with(callee, &[value, table], at));
        }
        let none = self.add(Expr::NoneValue, at);
        let callee = self.tree.symbols.known(FIELDS);
        let table = self.call_with(callee, &[value, table, none], at);
        let callee = self.of_library(self.dataclasses(), "_fields_in");
        Ok(self.call_with(callee, &[table], at))
    }

    /// `InitVar[int]` in the line of a field.
    pub(super) fn passed_type(&mut self) -> Result<ExprId> {
        let start = self.advance();
        if !self.eat(Kind::OpenBracket) {
            return unsupported("an `InitVar` without its type is", Span::new(start.lo, start.hi));
        }
        let ty = self.annotation()?;
        self.expect(Kind::CloseBracket)?;
        Ok(ty)
    }

    /// Keeps `name: InitVar[int]`, which is no attribute of the object.
    pub(super) fn pass_on(&mut self, param: Param, before: usize) -> Result<()> {
        if let Some(value) = param.default
            && let Expr::Call { .. } = self.tree[value]
        {
            return fail("an `InitVar` can't have a `default_factory`", self.tree.name_span(param.name), "");
        }
        let class = self.class.expect("it is being read");
        self.passed_on.push(Passed { class, before: before as u32, param });
        self.has_options = true;
        Ok(())
    }

    /// Python has each `ClassVar` in the table, too. `fields` doesn't show that, but the table does.
    pub(super) fn leaves_out_of_table(&self, name: Name) -> Result<()> {
        let mut own = (0..self.source.files().len()).filter(|&file| !Source::is_library(file));
        if !self.has_tables || !own.any(|file| self.source.text_of(file).contains(TABLE)) {
            return Ok(());
        }
        let what = format!("a `ClassVar` in a data class of a program that uses `{TABLE}` is");
        let problem = Diagnostic::unsupported(&what, self.tree.name_span(name));
        Err(Box::new(problem.help("`dataclasses.fields` gives the fields without it")))
    }

    /// The table with the fields of a data class. Those of its bases are the same objects as there.
    pub(super) fn write_table(&mut self, class: Name, all: &[Attribute]) {
        let (at, number) = (class.at, self.class.expect("it is being read"));
        let field = self.of_library(self.dataclasses(), "Field");
        let ty = {
            let [key, value] = [Sym::of(Builtin::Str), field].map(|name| self.add(Expr::Name(name), at));
            self.type_with(Builtin::Dict, &[key, value], at)
        };
        self.share(TABLE, at, Some(ty), |p| {
            let mut entries = vec![];
            for attribute in all {
                let key = p.name_as_text(attribute.param.name, at);
                let above = &p.tree.classes.get(attribute.class as usize);
                let above = above.filter(|above| attribute.class != number && above.generic.is_none());
                let value = match above.map(|above| above.name.sym) {
                    Some(above) => {
                        let object = p.add(Expr::Name(above), at);
                        let name = p.tree.symbols.known(TABLE);
                        let object = p.add(Expr::Attribute { object, name }, at);
                        let index = p.name_as_text(attribute.param.name, at);
                        p.add(Expr::Item { object, index }, at)
                    }
                    None => p.field_object(field, attribute, at),
                };
                entries.extend([key, value]);
            }
            p.dict_expr(&entries, at)
        });
    }

    /// `Field("name", "int", 3, MISSING, ...)`
    fn field_object(&mut self, field: Sym, attribute: &Attribute, at: u32) -> ExprId {
        let Attribute { param, options, .. } = *attribute;
        let missing = self.of_library(self.dataclasses(), "MISSING");
        let name = self.name_as_text(param.name, at);
        let ty = self.type_in_field(attribute, at);
        let (mut default, mut factory) = (Expr::Name(missing), Expr::Name(missing));
        match param.default.map(|value| self.tree[value]) {
            Some(Expr::Call { callee, .. }) => factory = Expr::Name(callee),
            Some(value) => default = value,
            None => {}
        }
        let default = match (param.default, default) {
            (Some(value), Expr::Unary(..)) => self.value_again(value),
            _ => self.add(default, at),
        };
        let factory = self.add(factory, at);
        let mut values = vec![name, ty, default, factory];
        let is_by_name = options.is_by_name || param.given == Given::ByName;
        for is_on in [param.given != Given::Never, options.is_shown] {
            values.push(self.add(Expr::Bool(is_on), at));
        }
        values.push(self.add(options.is_hashed.map_or(Expr::NoneValue, Expr::Bool), at));
        values.push(self.add(Expr::Bool(options.is_compared), at));
        for value in [options.metadata, options.doc] {
            values.push(match value {
                Some(value) => self.value_again(value),
                None => self.add(Expr::NoneValue, at),
            });
        }
        values.push(self.add(Expr::Bool(is_by_name), at));
        values.push(self.text(if attribute.is_passed { "_FIELD_INITVAR" } else { "_FIELD" }.into(), at));
        self.call_with(field, &values, at)
    }

    /// What `field.type` gives.
    fn type_in_field(&mut self, attribute: &Attribute, at: u32) -> ExprId {
        let name = attribute.param.name;
        let written = self.type_after(name);
        let text = written.and_then(|span| self.type_as_text(span));
        let is_text = text.is_some();
        if let Some(text) = text.filter(|text| !text.is_empty()) {
            return self.text(text.into(), at);
        }
        if !self.source.needs_forms() {
            self.tree.typed_field.get_or_insert(name);
            return self.add(Expr::NoneValue, at);
        }
        let known = written.filter(|&span| {
            let is_refused = is_text || attribute.is_passed || self.source.refused().contains(&span);
            !is_refused && !self.names_later(span, at)
        });
        let Some(span) = known else {
            let refused = self.of_library(self.dataclasses(), "_NO_VALUE");
            return self.add(Expr::Name(refused), at);
        };
        self.tree.read_as_values.push(span);
        match self.read_again(span) {
            Ok(value) => {
                let callee = self.of_library(Source::VALUES, "_as_any");
                self.call_with(callee, &[value], at)
            }
            Err(problem) => {
                self.source.refuse(span);
                self.note(*problem);
                self.add(Expr::NoneValue, at)
            }
        }
    }

    /// Whether a type names something that isn't there when the class at `at` is made, which ends
    /// here. Python has a `ForwardRef` for it.
    fn names_later(&self, ty: Span, at: u32) -> bool {
        let Some(reader) = Reader::new(self.source, self.file) else { return true };
        let is_set = |name: usize| match reader.kind(name + 1) {
            _ if name > 0 && (reader.kind(name - 1) == Some(Kind::Class) || reader.text(name - 1) == "type") => true,
            Some(Kind::Assign | Kind::Colon) => starts_statement(&reader.words, name),
            _ => false,
        };
        let is_later = |&name: &usize| reader.words[name].lo == at || reader.words[name].lo > self.last;
        let mut names = (0..reader.words.len()).filter(|&word| reader.kind(word) == Some(Kind::Name));
        let is_in_type = |&name: &usize| ty.lo <= reader.words[name].lo && reader.words[name].hi <= ty.hi;
        let is_whole = |&name: &usize| name.checked_sub(1).is_none_or(|before| reader.text(before) != ".");
        let named: Vec<&str> =
            names.clone().filter(is_in_type).filter(is_whole).map(|name| reader.text(name)).collect();
        names.any(|name| is_later(&name) && is_set(name) && named.contains(&reader.text(name)))
    }

    /// Where the user wrote the type of a field.
    fn type_after(&self, name: Name) -> Option<Span> {
        let mut code = self.lexer.skim(self.tree.name_span(name).hi).skip_while(|part| part.1 == b' ');
        let (colon, ..) = code.next().filter(|part| part.1 == b':')?;
        let end = code.find(|&(_, byte, depth)| depth == 0 && matches!(byte, b'=' | b'\n' | b'#' | b';'));
        let (start, end) = (colon + 1, end.map_or(self.source.range(self.file).end, |end| end.0));
        let text = &self.source.padded()[start..end];
        let start = start + text.len() - text.trim_start().len();
        Some(self.source.before_types(Span::new(start as u32, (start + text.trim().len()) as u32)))
    }

    /// Whether `from __future__ import annotations` makes a text of each annotation in this file.
    pub(super) fn has_texts_for_types(&self) -> bool {
        self.files[self.file].helpers.iter().any(|helper| helper.1 == Helper::Annotations)
    }

    /// The type of a field, if it is a text in Python. That text is empty if it isn't known.
    fn type_as_text(&self, written: Span) -> Option<String> {
        let text = self.source.snippet(written);
        match self.has_texts_for_types() {
            true => Some(written_again(text).unwrap_or_default()),
            false => in_quotes(text).map(str::to_string),
        }
    }

    /// Whether `name = ...` calls `make_dataclass`, if the parser is at the `=`.
    pub(super) fn makes_data(&self) -> bool {
        self.helper(self.ahead.sym) == Some(Helper::NewData) && self.lexer.is_called(self.ahead.hi)
    }

    /// `Move = make_dataclass("Move", ["i", ("j", int)])`, from the `=` on.
    pub(super) fn data_class(&mut self, name: Name) -> Result<()> {
        if self.in_function || self.in_loop || self.depth > 0 || self.class.is_some() {
            return unsupported("a class inside other code is", self.tree.name_span(name));
        }
        let id = self.open();
        self.tree.stmt_spans[id.0 as usize].lo = name.at;
        self.advance();
        let name = self.define(name)?;
        let methods = self.tree.functions.len() as u32;
        self.first_shared = self.tree.shared.len();
        let number = self.tree.classes.len() as u32;
        (self.class, self.class_name) = (Some(number), Some(name.sym));
        self.advance();
        self.expect(Kind::OpenParen)?;
        let text = self.span();
        self.expect(Kind::Str)?;
        self.check_name_of(text, name, "make_dataclass")?;
        self.expect(Kind::Comma)?;
        let first = self.tok.lo;
        let mut fields = self.fields_in_call()?;
        let (mut data, mut given, mut base) = (Data::default(), Given::default(), None);
        while self.eat(Kind::Comma) && !self.is(Kind::CloseParen) {
            let option = self.name("an option")?;
            self.expect(Kind::Assign)?;
            match self.tree.name(option) {
                "bases" => base = self.bases_in_call()?,
                _ => self.data_option(option, "make_dataclass", &mut data, &mut given)?,
            }
        }
        self.expect(Kind::CloseParen)?;
        let usual = fields.iter_mut().filter(|field| field.given == Given::default());
        usual.for_each(|field| field.given = given);
        self.has_options |= given != Given::default();
        let list = self.keep_params(&fields);
        self.data_methods(name, base, &mut data, list)?;
        (self.class, self.class_name) = (None, None);
        self.tree.bases.extend(base.map(|base| (number, Base::Class(base, None))));
        self.tree.classes.push(Class {
            name,
            file: self.file as u32,
            base,
            data: Some(data),
            fields: list,
            shared: List { start: self.first_shared as u32, len: (self.tree.shared.len() - self.first_shared) as u32 },
            methods: (methods, self.tree.functions.len() as u32),
            end: self.tree.exprs.len() as u32,
            kind: ClassKind::Written,
            ..NO_CLASS
        });
        self.last_defined = Some(name.sym);
        self.close(id, StmtKind::Class(number));
        self.tell_bases(number, first, &[])?;
        self.note_class(name);
        Ok(())
    }

    /// `["i", ("j", int), ("k", int, 3)]`
    fn fields_in_call(&mut self) -> Result<Vec<Param>> {
        let end = match self.tok.kind {
            Kind::OpenBracket => Kind::CloseBracket,
            Kind::OpenParen => Kind::CloseParen,
            _ => return unsupported("a data class whose fields are computed is", self.span()),
        };
        self.advance();
        let mut fields: Vec<Param> = vec![];
        while !self.is(end) {
            let is_tuple = self.eat(Kind::OpenParen);
            let name = self.name_in_text()?;
            if let Some(same) = fields.iter().find(|field| field.name.sym == name.sym) {
                let title = format!("two attributes are named `{}`", self.tree.name(name));
                let problem = Diagnostic::new("E0304", title, self.tree.name_span(name), "");
                return Err(Box::new(problem.also(self.tree.name_span(same.name), "the first one")));
            }
            let mut field = Param { name, ty: None, default: None, given: Given::default() };
            if is_tuple {
                self.expect(Kind::Comma)?;
                if !self.is(Kind::CloseParen) {
                    field.ty = Some(self.annotation()?);
                    self.eat(Kind::Comma);
                }
                if !self.is(Kind::CloseParen) {
                    self.default_of_field(&mut field)?;
                    self.eat(Kind::Comma);
                }
                self.expect(Kind::CloseParen)?;
            }
            if field.ty.is_none() {
                self.has_any = true;
                field.ty = Some(self.add(Expr::Name(Sym::ANY), name.at));
            }
            fields.push(field);
            if !self.eat(Kind::Comma) {
                break;
            }
        }
        self.expect(end)?;
        Ok(fields)
    }

    /// `"name"`, as the name that it says.
    fn name_in_text(&mut self) -> Result<Name> {
        let token = self.tok;
        let span = self.span();
        self.expect(Kind::Str)?;
        let written = self.lexer.text(token);
        let text = written.trim_matches(['"', '\'']);
        let is_letter = |c: char| c == '_' || c.is_alphanumeric();
        if text.is_empty() || written.len() != text.len() + 2 || !text.chars().all(is_letter) {
            return fail("this can't be the name of a field", span, "");
        }
        let sym = self.tree.symbols.known(text);
        if text.starts_with(|c: char| c.is_ascii_digit()) || (sym.0 as usize) < crate::token::KEYWORDS.len() {
            return fail(format!("`{text}` can't be the name of a field"), span, "");
        }
        Ok(Name { sym, at: token.lo + 1 })
    }

    /// `(Base,)`
    fn bases_in_call(&mut self) -> Result<Option<Name>> {
        self.expect(Kind::OpenParen)?;
        if self.eat(Kind::CloseParen) {
            return Ok(None);
        }
        let first = self.tok;
        self.name("a class")?;
        let base = self.of_module(first)?;
        let is_one = self.eat(Kind::Comma) && self.eat(Kind::CloseParen);
        if !is_one || self.helper(base.sym).is_some() {
            return unsupported("these bases for `make_dataclass` are", Span::new(first.lo, self.last));
        }
        let sym = if base.hi == first.hi { self.meaning(first.sym) } else { base.sym };
        Ok(Some(Name { sym, at: first.lo }))
    }
}

impl Options {
    /// Whether the hash of an object asks for this one.
    pub(super) fn counts_for_hash(&self) -> bool {
        self.is_hashed.unwrap_or(self.is_compared)
    }
}
