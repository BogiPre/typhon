//! Annotations as values: `f.__annotations__`, `get_type_hints(f)` and what else asks for them.
//!
//! In a program that does so, each file starts with a call of a function that notes the
//! annotations of all its classes and functions. As in Python, nobody computes one of them before
//! somebody asks.

use super::fields::{in_quotes, written_again};
use super::*;
use crate::bases::Bases;
use crate::examples::{header_end, next_line};
use crate::texts::{Reader, closing, end_of_block, is_closing, is_opening, mentions, starts_statement};
use crate::variables::Owners;
use std::ops::Range;

/// What a text means where the value of an annotation is read.
#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum Quotes {
    /// A text, as everywhere else.
    #[default]
    Text,
    /// A type, if there is nothing else, such as `"list[int]"`.
    Outer,
    /// A type.
    All,
}

/// What the function that is called at the start of a file has to note.
pub(super) struct Notes<'a> {
    function: Name,
    reader: Reader<'a>,
    all: Vec<Annotated>,
}

/// A class or a function with its annotations, by the tokens of its file.
struct Annotated {
    is_class: bool,
    /// Its name.
    name: usize,
    /// The names, and the types without the quotes, stars or defaults around them.
    all: Vec<(usize, Range<usize>)>,
    result: Option<Range<usize>>,
    /// What stands between the brackets after its name.
    params: Range<usize>,
    /// The name of the class around it, or of the class itself.
    class: Option<usize>,
}

/// Whether some file of the program asks for annotations.
pub(super) fn are_asked(source: &Source) -> bool {
    ["__annotations__", "get_type_hints", "get_annotations"].iter().any(|name| mentions(source, name))
}

/// All classes and functions of a file.
fn annotated(reader: &Reader) -> Vec<Annotated> {
    let words = &reader.words;
    let block = |at: usize| {
        let start = header_end(words, at);
        start..end_of_block(words, start)
    };
    let is_class = |&at: &usize| words[at].kind == Kind::Class;
    let classes: Vec<(usize, Range<usize>)> = (0..words.len()).filter(is_class).map(|at| (at + 1, block(at))).collect();
    let starts = (0..words.len()).filter(|&at| matches!(words[at].kind, Kind::Class | Kind::Def));
    let one = |at: usize| {
        let (is_class, name) = (is_class(&at), at + 1);
        let params = match reader.kind(name + 1) {
            Some(Kind::OpenBracket) => name + 2..closing(words, name + 1),
            _ => 0..0,
        };
        let around = classes.iter().rfind(|class| class.1.contains(&at)).map(|class| class.0);
        let class = if is_class { Some(name) } else { around };
        if is_class {
            return Annotated { is_class, name, all: of_class(words, block(at)), result: None, params, class };
        }
        let open = if params.is_empty() { name + 1 } else { params.end + 1 };
        let is_star = |at: usize| matches!(words[at].kind, Kind::Star | Kind::StarStar);
        let all = reader.arguments(open).into_iter().filter_map(|param| {
            let name = param.start + is_star(param.start) as usize;
            let is_one = param.contains(&name) && reader.kind(name + 1) == Some(Kind::Colon);
            is_one.then(|| (name, name + 2..end_of_type(words, name + 2).min(param.end)))
        });
        let (all, close) = (all.collect(), closing(words, open));
        let result = (reader.kind(close + 1) == Some(Kind::Arrow)).then(|| close + 2..header_end(words, at) - 1);
        Annotated { is_class, name, all, result, params, class }
    };
    starts.map(one).collect()
}

/// `name: type` in the body of a class, also in the blocks inside of it.
fn of_class(words: &[Token], body: Range<usize>) -> Vec<(usize, Range<usize>)> {
    let (mut all, mut at, mut depth) = (vec![], body.start, 0);
    while at < body.end {
        let kind = words[at].kind;
        depth += is_opening(kind) as i32 - is_closing(kind) as i32;
        let is_start = depth == 0 && starts_statement(words, at);
        match kind {
            Kind::Def | Kind::Class if is_start => at = end_of_block(words, header_end(words, at)),
            Kind::Name if is_start && words.get(at + 1).is_some_and(|next| next.kind == Kind::Colon) => {
                let end = end_of_type(words, at + 2);
                all.push((at, at + 2..end));
                let line = next_line(words, end);
                at = (end..line).find(|&at| words[at].kind == Kind::Semicolon).unwrap_or(line);
            }
            _ => at += 1,
        }
    }
    all
}

/// Where a type ends that starts here.
fn end_of_type(words: &[Token], start: usize) -> usize {
    let mut depth = 0;
    let is_end = |word: &Token| {
        let is_there = depth == 0 && matches!(word.kind, Kind::Assign | Kind::Newline | Kind::Semicolon);
        depth += is_opening(word.kind) as i32 - is_closing(word.kind) as i32;
        is_there
    };
    words[start..].iter().position(is_end).map_or(words.len(), |size| start + size)
}

impl<'a> Parser<'a> {
    pub(super) fn annotations(&self) -> usize {
        self.source.module("annotationlib").expect("it is a part of the library")
    }

    /// At the start of a file: calls the function that `end_notes` writes.
    pub(super) fn start_notes(&mut self) -> Option<Notes<'a>> {
        if !self.has_annotations || self.in_library || self.needs.is_some() || self.source.is_made(self.file) {
            return None;
        }
        let reader = Reader::new(self.source, self.file)?;
        let all = annotated(&reader);
        if all.is_empty() {
            return None;
        }
        let at = self.source.range(self.file).start as u32;
        let function = Name { sym: self.tree.symbols.fresh("<module>"), at };
        let id = self.open();
        let call = self.call_with(function.sym, &[], at);
        self.close(id, StmtKind::Expr(call));
        Some(Notes { function, reader, all })
    }

    /// At its end, where all names are known: writes that function.
    pub(super) fn end_notes(&mut self, notes: Notes<'a>) -> Result<()> {
        let Notes { function: name, reader, all } = notes;
        let (at, here) = (name.at, (self.tok, self.last));
        (self.tok.lo, self.last) = (at, at);
        let (id, number) = (self.open(), self.new_function());
        let returns = self.add(Expr::NoneValue, at);
        let outer = self.enter_function();
        let (first, exprs) = (self.next_stmt(), self.tree.exprs.len() as u32);
        for one in &all {
            // Whatever is made for it says that it comes from its name.
            (self.tok.lo, self.last) = (reader.words[one.name].lo, reader.words[one.name].hi);
            self.note_annotated(&reader, one, &all)?;
        }
        (self.tok.lo, self.last) = (at, at);
        self.tree.functions[number as usize] = Function {
            name,
            returns: Some(returns),
            params: self.keep_params(&[]),
            file: self.file as u32,
            header: Span::new(at, at),
            body: (first, self.next_stmt()),
            exprs: (exprs, self.tree.exprs.len() as u32),
            ..NO_FUNCTION
        };
        self.leave_function(outer);
        self.close(id, StmtKind::Def(number));
        self.tree.noted.push(number);
        (self.tok, self.last) = here;
        Ok(())
    }

    /// After a class: `_note_class(Plain, "12")`
    pub(super) fn note_class(&mut self, class: Name) {
        if !self.has_annotations || self.in_library || self.needs.is_some() {
            return;
        }
        let id = self.open();
        let kind = self.add(Expr::Name(class.sym), class.at);
        let place = self.text(class.at.to_string().into(), class.at);
        let callee = self.of_library(self.annotations(), "_note_class");
        let call = self.call_with(callee, &[kind, place], class.at);
        self.close(id, StmtKind::Expr(call));
    }

    /// `_note("12", "", "__main__", (), {}, lambda: {"a": int}, None, None)`
    fn note_annotated(&mut self, reader: &Reader<'a>, one: &Annotated, all: &[Annotated]) -> Result<()> {
        let at = reader.words[one.name].lo;
        let is_it = |class: &&Class| class.name.at == at && class.kind == ClassKind::Written;
        let class = if one.is_class { self.tree.classes.iter().position(|class| is_it(&class)) } else { None };
        if one.is_class && class.is_none() {
            // The parser went past it.
            return Ok(());
        }
        let (mut kind, mut above) = ("", vec![]);
        if let Some(number) = class {
            let class = &self.tree.classes[number];
            kind = match class.like {
                Like::Tuple if class.base.is_none() => "tuple",
                Like::Dict => "dict",
                _ => "",
            };
            let line = match kind {
                "dict" => self.tables_above(number as u32),
                _ => Bases::line(&self.tree, number as u32).into_iter().skip(1).rev().collect(),
            };
            let classes = line.into_iter().map(|class| &self.tree.classes[class as usize]);
            above =
                classes.filter(|class| !Source::is_library(class.file as usize)).map(|class| class.name.at).collect();
        }
        // Python only knows the function with the code by this name.
        let written = match one.is_class {
            false => all[all.iter().position(|other| std::ptr::eq(other, one)).expect("it is one of them")..]
                .iter()
                .find(|other| !self.is_overload(reader, other))
                .unwrap_or(one),
            true => one,
        };
        let id = self.open();
        let place = self.text(at.to_string().into(), at);
        let kind = self.text(kind.into(), at);
        let module = self.text(self.tree.module_of(self.file as u32).to_string().into(), at);
        let start = self.items.len();
        for place in above {
            let place = self.text(place.to_string().into(), at);
            self.items.push(place);
        }
        let above = finish(start, &mut self.items, &mut self.tree.items);
        let above = self.add(Expr::Tuple(above), at);
        let mut texts = vec![];
        if self.mentions("get_annotations") {
            for (name, ty) in self.names_and_types(reader, written) {
                // The library stops the program if somebody asks for one without a text.
                let text = self.annotation_as_text(self.as_written(reader, &ty)).unwrap_or_default();
                texts.extend([self.text(name.into(), at), self.text(text.into(), at)]);
            }
        }
        let texts = self.dict_expr(&texts, at);
        let is_text = self.has_texts_for_types();
        let has_quotes = |quotes: Quotes| {
            self.names_and_types(reader, written).iter().any(|(_, ty)| match quotes {
                Quotes::Outer => ty.len() == 1 && reader.kind(ty.start) == Some(Kind::Str),
                _ => ty.clone().any(|word| reader.kind(word) == Some(Kind::Str)),
            })
        };
        let needs = [
            self.mentions("eval_str") && (is_text || has_quotes(Quotes::Outer)),
            self.mentions("get_type_hints") && (is_text || has_quotes(Quotes::All)),
        ];
        if self.is_without_values(reader, written, all) {
            // Whoever asks for these finds nothing, which stops the program.
            self.close(id, StmtKind::Pass);
            return Ok(());
        }
        let raw = self.table_of_annotations(reader, written, Quotes::Text, is_text)?;
        // Reading `"A"` once gives a type, but if the annotation is a text already, that is `"A"`.
        let outer = if is_text { Quotes::Text } else { Quotes::Outer };
        let mut others = [outer, Quotes::All].into_iter().zip(needs).map(|(quotes, is_needed)| match is_needed {
            true => self.table_of_annotations(reader, written, quotes, false),
            false => Ok(self.add(Expr::NoneValue, at)),
        });
        let [read, whole] = [others.next(), others.next()].map(|other| other.expect("there are two"));
        drop(others);
        let callee = self.of_library(self.annotations(), "_note");
        let call = self.call_with(callee, &[place, kind, module, above, texts, raw, read?, whole?], at);
        self.close(id, StmtKind::Expr(call));
        Ok(())
    }

    /// The classes above a `TypedDict`, whose tables Python puts into its own one after the other.
    fn tables_above(&self, class: u32) -> Vec<u32> {
        let bases = self.tree.bases.iter().filter(|base| base.0 == class);
        let bases = bases.filter_map(|base| match base.1 {
            Base::Class(name, _) => self.tree.classes.iter().position(|class| class.name.sym == name.sym),
            _ => None,
        });
        bases.flat_map(|base| [self.tables_above(base as u32), vec![base as u32]].concat()).collect()
    }

    /// Whether a function only says how another one can be called.
    fn is_overload(&self, reader: &Reader<'a>, one: &Annotated) -> bool {
        let def = one.name - 1;
        let def = def - (def > 0 && reader.kind(def - 1) == Some(Kind::Async)) as usize;
        // The names right above it, one in each line.
        let mut line = def;
        while line >= 2 && reader.kind(line - 1) == Some(Kind::Newline) {
            let start = (0..line - 1).rev().find(|&at| starts_statement(&reader.words, at)).unwrap_or(0);
            if reader.kind(start) != Some(Kind::At) {
                return false;
            }
            let name = reader.text(line - 2);
            let is_it =
                |helper: &(Sym, Helper)| helper.1 == Helper::Overload && self.tree.symbols.name(helper.0) == name;
            if name == "overload" || self.files[self.file].helpers.iter().any(is_it) {
                return true;
            }
            line = start;
        }
        false
    }

    /// Everything that has an annotation, by the name that Python gives it.
    fn names_and_types(&self, reader: &Reader<'a>, one: &Annotated) -> Vec<(String, Range<usize>)> {
        let class = one.class.map(|class| reader.text(class).trim_start_matches('_'));
        let named = one.all.iter().map(|(name, ty)| {
            let name = reader.text(*name);
            let is_private = name.starts_with("__") && !name.ends_with("__");
            let name = match class.filter(|class| is_private && !class.is_empty()) {
                Some(class) => format!("_{class}{name}"),
                None => name.to_string(),
            };
            (name, ty.clone())
        });
        // The compiler adds types that nobody wrote. Only the last one with a name counts, in the
        // place of the first.
        let mut all: Vec<(String, Range<usize>)> = vec![];
        let result = one.result.clone().map(|ty| ("return".to_string(), ty));
        let is_written = |span: Span| span.lo < span.hi;
        for (name, ty) in named.chain(result).filter(|(_, ty)| is_written(self.as_written(reader, ty))) {
            match all.iter_mut().find(|known| known.0 == name) {
                Some(known) => known.1 = ty,
                None => all.push((name, ty)),
            }
        }
        all
    }

    /// Where the user wrote an annotation, which can be another type than the one for the compiler.
    fn as_written(&self, reader: &Reader<'a>, ty: &Range<usize>) -> Span {
        self.source.before_types(reader.span(ty))
    }

    /// Whether an annotation has a type parameter, or something else that only exists in there.
    fn is_without_values(&self, reader: &Reader<'a>, one: &Annotated, all: &[Annotated]) -> bool {
        let is_around = |other: &&Annotated| {
            let body = header_end(&reader.words, other.name - 1);
            other.name <= one.name && one.name < end_of_block(&reader.words, body)
        };
        let params = all.iter().filter(is_around).flat_map(|other| other.params.clone()).filter(|&word| {
            let before = reader.kind(word - 1);
            matches!(before, Some(Kind::OpenBracket | Kind::Comma | Kind::Star | Kind::StarStar))
        });
        let params: Vec<&str> = params.map(|word| reader.text(word)).collect();
        let owners = Owners::new(reader);
        let is_own = |word: usize| {
            let text = reader.text(word);
            params.contains(&text) || reader.kind(word) == Some(Kind::Name) && owners.has_own(one.name, text)
        };
        self.names_and_types(reader, one).into_iter().any(|(_, mut ty)| ty.any(is_own))
    }

    /// `_checked({"a": int, "b": Plain}, "Plain", "12")`, as Python fails where it finds the name of
    /// a class that isn't there yet. The values are all expressions from `first` on. A class that
    /// ends before what has the annotations is there when somebody asks.
    fn checked_table(&mut self, reader: &Reader<'a>, one: &Annotated, first: usize, table: ExprId) -> ExprId {
        let words = &reader.words;
        let is_there = |class: Name| {
            let name = words.partition_point(|word| word.hi <= class.at);
            let end = match name.checked_sub(1).filter(|&before| words[before].kind == Kind::Class) {
                Some(class) => end_of_block(words, header_end(words, class)),
                None => next_line(words, name),
            };
            end <= one.name
        };
        let (at, mut needed) = (words[one.name].lo, Vec::<(Name, Span)>::new());
        // Without a base with an `__init_subclass__`, nobody can ask a class before it has its name.
        let is_itself = |class: &Class| one.is_class && class.name.at == at && class.base.is_none();
        for (expr, &span) in self.tree.exprs[first..].iter().zip(&self.tree.expr_spans[first..]) {
            let Expr::Name(sym) = *expr else { continue };
            let is_it = |class: &&Class| class.file as usize == self.file && class.name.sym == sym;
            if let Some(class) = self.tree.classes.iter().find(is_it)
                && !(is_there(class.name) || is_itself(class))
                && !needed.iter().any(|known| known.0 == class.name)
            {
                needed.push((class.name, span));
            }
        }
        let callee = self.of_library(self.annotations(), "_checked");
        needed.into_iter().fold(table, |table, (name, span)| {
            let text = self.tree.symbols.name(name.sym).into();
            let (text, place) = (self.text(text, at), self.text(name.at.to_string().into(), at));
            let checked = self.call_with(callee, &[table, text, place], at);
            self.tree.expr_spans[checked.index()] = span;
            checked
        })
    }

    /// What Python shows for an annotation that nobody computes. Nothing if that isn't simple.
    fn annotation_as_text(&self, written: Span) -> Option<String> {
        let text = self.source.snippet(written);
        let inner = in_quotes(text).filter(|_| !self.has_texts_for_types());
        inner.map(str::to_string).or_else(|| written_again(text))
    }

    /// `lambda: {"a": int, "return": bool}`
    fn table_of_annotations(
        &mut self,
        reader: &Reader<'a>,
        one: &Annotated,
        quotes: Quotes,
        as_texts: bool,
    ) -> Result<ExprId> {
        let at = reader.words[one.name].lo;
        let all: Vec<(String, Range<usize>, Span)> = {
            let all = self.names_and_types(reader, one).into_iter();
            all.map(|(name, ty)| (name, ty.clone(), self.as_written(reader, &ty))).collect()
        };
        let is_known = |span: Span| match as_texts {
            true => self.annotation_as_text(span).is_some(),
            false => !self.source.refused().contains(&span),
        };
        if let Some(&(.., span)) = all.iter().find(|one| !is_known(one.2)) {
            return self.refused_table(span, at);
        }
        let class = one.class.map(|class| reader.words[class].lo);
        let class = class.and_then(|at| self.tree.classes.iter().find(|class| class.name.at == at));
        let class = class.map(|class| class.name.sym);
        self.function_of(
            "__annotate__",
            |_, _| Ok(()),
            |_, _| Ok(()),
            |this, _| {
                let sees = class.map(|class| this.enter_scope_again(class));
                let named = std::mem::replace(&mut this.class_name, class);
                let (first, mut entries) = (this.tree.exprs.len(), vec![]);
                for (name, ty, span) in all {
                    entries.push(this.text(name.into(), at));
                    let value = match as_texts {
                        true => this.annotation_as_text(span).map(|text| this.text(text.into(), at)),
                        false => {
                            let is_whole = ty.len() > 1 && quotes == Quotes::Outer;
                            let quotes = if is_whole { Quotes::Text } else { quotes };
                            let outer = std::mem::replace(&mut this.quotes, quotes);
                            this.tree.read_as_values.push(span);
                            // If it can't be read, the program is read again without it.
                            let value = this.read_again(span).inspect_err(|_| this.source.refuse(span))?;
                            this.quotes = outer;
                            Some(value)
                        }
                    };
                    let value = value.expect("those without a text are refused");
                    let callee = this.of_library(Source::VALUES, "_as_any");
                    entries.push(this.call_with(callee, &[value], at));
                }
                this.class_name = named;
                if let Some(sees) = sees {
                    this.leave_scope(sees);
                }
                let table = this.dict_expr(&entries, at);
                Ok(if as_texts { table } else { this.checked_table(reader, one, first, table) })
            },
        )
    }

    /// `lambda: {}`, but a call of it stops the program because of an annotation.
    fn refused_table(&mut self, annotation: Span, at: u32) -> Result<ExprId> {
        let text = self.source.snippet(annotation).split_whitespace().collect::<Vec<_>>().join(" ");
        self.function_of(
            "__annotate__",
            |_, _| Ok(()),
            |this, _| {
                let id = this.open();
                let is_allowed = this.add(Expr::Bool(false), at);
                let text = this.text(format!("the annotation `{text}` as a value is not supported yet").into(), at);
                let callee = this.of_library(this.annotations(), "RefuseLater");
                let call = this.call_with(callee, &[is_allowed, text], at);
                this.close(id, StmtKind::Expr(call));
                Ok(())
            },
            |this, _| Ok(this.dict_expr(&[], at)),
        )
    }

    /// A text in the value of an annotation, if it is a type there.
    pub(super) fn quoted_value(&mut self) -> Result<ExprId> {
        let quotes = self.quotes;
        if quotes == Quotes::Outer {
            self.quotes = Quotes::Text;
        }
        let value = self.quoted_type();
        self.quotes = quotes;
        value
    }

    /// What stands between the brackets after a type that is a value. In `Literal["a"]` and behind
    /// the type in `Annotated[int, "in metres"]`, a text is only a text.
    pub(super) fn index_of_form(&mut self, form: ExprId) -> Result<ExprId> {
        if self.quotes != Quotes::All {
            return self.index();
        }
        let index = match self.name_of_special(form) {
            Some("Literal") => {
                self.quotes = Quotes::Text;
                self.index()
            }
            Some("Annotated") => {
                let (lo, first) = (self.tok.lo, self.items.len());
                let ty = self.expression()?;
                self.items.push(ty);
                self.quotes = Quotes::Text;
                while self.eat(Kind::Comma) && !self.is(Kind::CloseBracket) {
                    let other = self.expression()?;
                    self.items.push(other);
                }
                let all = finish(first, &mut self.items, &mut self.tree.items);
                Ok(self.add(Expr::Tuple(all), lo))
            }
            _ => return self.index(),
        };
        self.quotes = Quotes::All;
        index
    }

    /// `object.__annotations__`, from what the library knows about the place of the object.
    pub(super) fn annotations_of(&mut self, place: ExprId, lo: u32) -> Result<ExprId> {
        if matches!(self.tok.kind, Kind::Assign | Kind::Colon) {
            return unsupported("setting `__annotations__` is", Span::new(lo, self.last));
        }
        let callee = self.of_library(self.annotations(), "_annotations_at");
        Ok(self.call_with(callee, &[place], lo))
    }

    /// How the library knows a class or a function.
    fn place_of(&mut self, object: ExprId, lo: u32) -> ExprId {
        let known = self.about_type(object, Detail::Place, lo);
        known.unwrap_or_else(|| self.add(Expr::Attribute { object, name: Sym::DUNDER_ANNOTATIONS }, lo))
    }

    /// `getattr(object, "__annotations__")`, with or without another value, and `hasattr`.
    pub(super) fn annotations_by_name(&mut self, callee: Sym, args: List, lo: u32) -> Option<ExprId> {
        let values: Vec<ExprId> = self.tree.args[args.range()].iter().map(|arg| arg.value).collect();
        let [object, name, ref default @ ..] = values[..] else { return None };
        let Expr::Str(text) = self.tree[name] else { return None };
        if !self.has_annotations || self.in_library || &*self.tree.texts[text as usize] != "__annotations__" {
            return None;
        }
        let callee = match (self.tree.symbols.name(callee), default) {
            ("getattr", []) => "_annotations_at",
            ("getattr", [_]) => "_annotations_or",
            ("hasattr", []) => "_has_annotations",
            _ => return None,
        };
        let args = [&[self.place_of(object, lo)], default].concat();
        let callee = self.of_library(self.annotations(), callee);
        Some(self.call_with(callee, &args, lo))
    }

    /// `get_type_hints(object)` or `get_annotations(object)`, from the parenthesis on.
    pub(super) fn ask_annotations(&mut self, asked: Helper, lo: u32) -> Result<ExprId> {
        self.advance();
        let start = self.tok.lo;
        let object = self.expression()?;
        let place = self.place_of(object, start);
        let names: &[&str] = if asked == Helper::TypeHints { &["include_extras"] } else { &["eval_str", "format"] };
        let mut given: Vec<Option<ExprId>> = vec![None; names.len()];
        while self.eat(Kind::Comma) && !self.is(Kind::CloseParen) {
            let known = names.iter().position(|&name| name == self.lexer.text(self.tok));
            let (Some(known), Kind::Assign) = (known, self.ahead.kind) else {
                let what = if asked == Helper::TypeHints { "get_type_hints" } else { "get_annotations" };
                return unsupported(&format!("this argument of `{what}` is"), self.span());
            };
            self.advance();
            self.advance();
            given[known] = Some(self.expression()?);
        }
        self.expect(Kind::CloseParen)?;
        let usual = [Expr::Bool(false), Expr::Int(1)];
        let given = given.into_iter().zip(usual).map(|(given, usual)| given.unwrap_or_else(|| self.add(usual, lo)));
        let args: Vec<ExprId> = std::iter::once(place).chain(given.collect::<Vec<_>>()).collect();
        let callee = if asked == Helper::TypeHints { "_hints_at" } else { "_get_annotations" };
        let callee = self.of_library(self.annotations(), callee);
        Ok(self.call_with(callee, &args, lo))
    }
}
