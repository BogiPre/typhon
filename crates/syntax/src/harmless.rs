//! Which statements do nothing but give something a name. Only those can go if nobody needs them.

use crate::Symbols;
use crate::examples::{header_end, next_line};
use crate::meanings::Meanings;
use crate::parser::settled::after_block;
use crate::texts::{closing, end_of_block, is_opening};
use crate::token::Kind;
use std::ops::Range;

/// Decorators that take anything and do nothing else.
const PLAIN: &[&str] = &[
    "builtins.classmethod",
    "builtins.property",
    "builtins.staticmethod",
    "typing.final",
    "typing.overload",
    "typing.override",
];

/// The same for those that want a function right below them.
const WRAPPERS: &[&str] = &[
    "abc.abstractmethod",
    "contextlib.asynccontextmanager",
    "contextlib.contextmanager",
    "functools.cache",
    "functools.cached_property",
    "functools.lru_cache",
    "functools.singledispatch",
    "functools.singledispatchmethod",
];

/// Classes of the library that do nothing when somebody makes a class below them.
const CALM: &[&str] = &[
    "abc.ABC",
    "builtins.bytearray",
    "builtins.dict",
    "builtins.float",
    "builtins.frozenset",
    "builtins.list",
    "builtins.object",
    "builtins.set",
    "builtins.str",
    "collections.abc.AsyncIterable",
    "collections.abc.AsyncIterator",
    "collections.abc.Awaitable",
    "collections.abc.Collection",
    "collections.abc.Container",
    "collections.abc.Hashable",
    "collections.abc.Iterable",
    "collections.abc.Iterator",
    "collections.abc.Mapping",
    "collections.abc.MutableMapping",
    "collections.abc.MutableSequence",
    "collections.abc.MutableSet",
    "collections.abc.Reversible",
    "collections.abc.Sequence",
    "collections.abc.Set",
    "collections.abc.Sized",
    "typing.Protocol",
];

/// A class, as far as its words show it.
pub struct Class<'a> {
    /// Whether making it does nothing, if that is true for its base too.
    pub can_go: bool,
    /// Where each base starts. `None` if there is something else, such as a metaclass.
    pub bases: Option<Vec<usize>>,
    /// Whether it does something when somebody makes a class below it.
    pub has_hook: bool,
    pub methods: Vec<Method<'a>>,
}

#[derive(Clone)]
pub struct Method<'a> {
    pub name: &'a str,
    pub words: Range<usize>,
    /// Whether it can go, if nobody mentions its name.
    pub can_go: bool,
}

/// What the body of a class has set so far.
#[derive(Default)]
struct Body<'a> {
    names: Vec<&'a str>,
    properties: Vec<&'a str>,
    slots: Vec<&'a str>,
}

/// Reads statements of a file.
pub struct Harmless<'k, 'r, 'a> {
    pub known: &'k Meanings<'r, 'a>,
}

impl<'a> Harmless<'_, '_, 'a> {
    fn kind(&self, at: usize) -> Option<Kind> {
        self.known.reader.kind(at)
    }

    fn text(&self, at: usize) -> &'a str {
        self.known.reader.text(at)
    }

    /// Whether a function does nothing until somebody calls it. It has its `def` at this place, and
    /// its decorators start before that.
    pub fn function(&self, start: usize, def: usize) -> bool {
        self.is_quiet(start, def, &Body::default())
    }

    fn is_quiet(&self, start: usize, def: usize, body: &Body) -> bool {
        let words = &self.known.reader.words;
        let mut open = def + 2;
        if self.kind(open) == Some(Kind::OpenBracket) {
            open = closing(words, open) + 1;
        }
        // Python looks at the types only when somebody asks for them, but at the defaults at once.
        let is_fine = |param: Range<usize>| {
            let Some(at) = self.at_level(param.clone(), Kind::Assign) else { return true };
            let is_there = |name| body.names.contains(&self.text(name)) || self.is_there(name);
            self.literal(at + 1, false) == Some(param.end)
                || at + 2 == param.end && self.kind(at + 1) == Some(Kind::Name) && is_there(at + 1)
        };
        self.has_plain_decorators(start, def, body) && self.known.reader.arguments(open).into_iter().all(is_fine)
    }

    /// The first word of a kind that isn't inside of brackets.
    fn at_level(&self, within: Range<usize>, kind: Kind) -> Option<usize> {
        let mut at = within.start;
        while at < within.end {
            match self.kind(at)? {
                found if found == kind => return Some(at),
                found if is_opening(found) => at = closing(&self.known.reader.words, at),
                _ => {}
            }
            at += 1;
        }
        None
    }

    /// Whether a name certainly has a value at this place.
    fn is_there(&self, at: usize) -> bool {
        let name = self.text(at);
        let is_builtin = self.known.of(at).is_some_and(|path| path.starts_with("builtins."));
        is_builtin && Symbols::new(0).known(name).is_shared() || self.known.has(name, at)
    }

    fn has_plain_decorators(&self, start: usize, def: usize, body: &Body) -> bool {
        let words = &self.known.reader.words;
        let mut at = start;
        while self.kind(at) == Some(Kind::At) {
            let end = next_line(words, at);
            // Only `async` can stand between the last one and its `def`.
            let is_last = self.kind(end + 1) != Some(Kind::At);
            let is_fine = match self.known.path(at + 1) {
                Some((path, after)) if after == end => {
                    PLAIN.contains(&&path[..]) || is_last && WRAPPERS.contains(&&path[..])
                }
                Some((path, after)) if is_last && self.kind(after) == Some(Kind::OpenParen) => {
                    let inside = after + 1..closing(words, after);
                    inside.end + 1 == end
                        && match &path[..] {
                            "functools.lru_cache" => inside.clone().all(|at| self.is_size(at)),
                            "warnings.deprecated" => {
                                !inside.is_empty() && inside.clone().all(|at| self.kind(at) == Some(Kind::Str))
                            }
                            _ => false,
                        }
                }
                Some(_) => false,
                // `@size.setter`
                None => {
                    let name = self.text(at + 1);
                    end == at + 4
                        && body.properties.contains(&name)
                        && self.text(def + 1) == name
                        && matches!(self.text(at + 3), "deleter" | "getter" | "setter")
                }
            };
            if !is_fine {
                return false;
            }
            at = end + 1;
        }
        true
    }

    /// Whether a word can stand in the parentheses of `lru_cache(maxsize=128, typed=True)`.
    fn is_size(&self, at: usize) -> bool {
        match self.kind(at) {
            Some(Kind::Name) => matches!(self.text(at), "maxsize" | "typed") && self.kind(at + 1) == Some(Kind::Assign),
            kind => matches!(
                kind,
                Some(Kind::Assign | Kind::Comma | Kind::False | Kind::Int | Kind::NoneValue | Kind::True)
            ),
        }
    }

    /// Whether a statement only gives names plain values, or only says what type one has.
    pub fn assignment(&self, words: Range<usize>) -> bool {
        let is_end = |at: &usize| matches!(self.kind(*at), Some(Kind::Newline | Kind::Dedent | Kind::Semicolon));
        let end = words.clone().find(is_end).unwrap_or(words.end);
        let is_name = |at: usize| {
            let name = if at < end && self.kind(at) == Some(Kind::Name) { self.text(at) } else { return false };
            // Python reads most of the other ones itself.
            !(name.starts_with("__") && name.ends_with("__")) || name == "__all__"
        };
        let mut at = words.start;
        if is_name(at) && self.kind(at + 1) == Some(Kind::Colon) {
            let value = self.at_level(at + 2..end, Kind::Assign);
            return value.is_none_or(|value| self.literal(value + 1, false) == Some(end));
        }
        while is_name(at) && self.kind(at + 1) == Some(Kind::Assign) {
            at += 2;
        }
        at > words.start && self.literal(at, false) == Some(end)
    }

    /// The end of a plain value that starts here, such as `-1` or `("a", ["b"])`. The key of a
    /// dictionary and what is in a set can't be a list.
    fn literal(&self, at: usize, is_key: bool) -> Option<usize> {
        match self.kind(at)? {
            Kind::Int | Kind::Float | Kind::True | Kind::False | Kind::NoneValue | Kind::Ellipsis => Some(at + 1),
            Kind::Plus | Kind::Minus => matches!(self.kind(at + 1)?, Kind::Int | Kind::Float).then_some(at + 2),
            kind @ (Kind::Str | Kind::Bytes) => {
                let is_same = |at: &usize| self.kind(*at) == Some(kind);
                Some((at..).take_while(is_same).last()? + 1)
            }
            Kind::OpenParen => self.literals(at, Kind::CloseParen, is_key),
            Kind::OpenBracket if !is_key => self.literals(at, Kind::CloseBracket, false),
            Kind::OpenBrace if !is_key => self.literals(at, Kind::CloseBrace, true),
            _ => None,
        }
    }

    fn literals(&self, open: usize, close: Kind, is_key: bool) -> Option<usize> {
        let mut at = open + 1;
        while self.kind(at)? != close {
            at = self.literal(at, is_key)?;
            if close == Kind::CloseBrace && self.kind(at)? == Kind::Colon {
                at = self.literal(at + 1, false)?;
            }
            match self.kind(at)? {
                Kind::Comma => at += 1,
                kind if kind == close => {}
                _ => return None,
            }
        }
        Some(at + 1)
    }

    /// Reads a class. It has its `class` at this place, and its decorators start before that.
    pub fn class(&self, start: usize, class: usize) -> Class<'a> {
        let words = &self.known.reader.words;
        let header = header_end(words, class);
        let (mut open, mut has_params) = (class + 2, false);
        if self.kind(open) == Some(Kind::OpenBracket) {
            (open, has_params) = (closing(words, open) + 1, true);
        }
        let bases = match self.kind(open) {
            Some(Kind::OpenParen) => self.bases(open),
            _ => Some(vec![]),
        };
        let mut found = Class {
            can_go: self.has_final_only(start, class)
                && !(has_params && bases.as_ref().is_none_or(|all| !all.is_empty())),
            bases,
            has_hook: false,
            methods: vec![],
        };
        let (mut body, mut at, end) = (Body::default(), header, end_of_block(words, header));
        while at < end {
            if matches!(self.kind(at), Some(Kind::Newline | Kind::Indent | Kind::Dedent | Kind::Semicolon)) {
                at += 1;
                continue;
            }
            at = self.member(&mut found, &mut body, at, end);
        }
        // Python refuses a name that is a slot and has a value.
        found.can_go &= body.slots.iter().all(|slot| !slot.starts_with("__") && !body.names.contains(slot));
        found
    }

    fn has_final_only(&self, start: usize, class: usize) -> bool {
        let mut at = start;
        while self.kind(at) == Some(Kind::At) {
            let end = next_line(&self.known.reader.words, at);
            if self.known.path(at + 1) != Some(("typing.final".into(), end)) {
                return false;
            }
            at = end + 1;
        }
        at == class
    }

    fn bases(&self, open: usize) -> Option<Vec<usize>> {
        let mut found = vec![];
        for words in self.known.reader.arguments(open) {
            let is_name = self.kind(words.start) == Some(Kind::Name);
            if is_name && self.kind(words.start + 1) == Some(Kind::Assign) {
                let is_abstract = self.known.path(words.start + 2) == Some(("abc.ABCMeta".into(), words.end));
                if self.text(words.start) != "metaclass" || !is_abstract {
                    return None;
                }
                continue;
            }
            let end = self.name_end(words.start);
            let is_index =
                self.kind(end) == Some(Kind::OpenBracket) && closing(&self.known.reader.words, end) + 1 == words.end;
            if !is_name || end != words.end && !is_index {
                return None;
            }
            found.push(words.start);
        }
        Some(found)
    }

    /// The end of a name such as `module.Class`.
    fn name_end(&self, at: usize) -> usize {
        let mut end = at + 1;
        while self.kind(end) == Some(Kind::Dot) {
            end += 2;
        }
        end
    }

    /// Whether a base is only a name.
    pub fn is_plain_base(&self, at: usize) -> bool {
        matches!(self.kind(self.name_end(at)), Some(Kind::Comma | Kind::CloseParen))
    }

    /// Reads one statement in the body of a class, and returns where it ends.
    fn member(&self, class: &mut Class<'a>, body: &mut Body<'a>, start: usize, end: usize) -> usize {
        let words = &self.known.reader.words;
        let mut at = start;
        while self.kind(at) == Some(Kind::At) {
            at = next_line(words, at) + 1;
        }
        let def = at + usize::from(self.kind(at) == Some(Kind::Async));
        if self.kind(def) == Some(Kind::Def) {
            let after = after_block(words, header_end(words, def)).min(end);
            let (name, is_quiet) = (self.text(def + 1), self.is_quiet(start, def, body));
            // Whoever makes an object of a class has to know what is still missing in it.
            let is_abstract = (start..at).any(|at| self.text(at) == "abstractmethod");
            let is_special = name.starts_with("__") && name.ends_with("__");
            class.can_go &= is_quiet;
            class.has_hook |= name == "__init_subclass__";
            class.methods.push(Method { name, words: start..after, can_go: is_quiet && !is_abstract && !is_special });
            let is_property = self.known.path(start + 1).is_some_and(|(path, _)| path == "builtins.property");
            body.properties.extend((start < at && is_property).then_some(name));
            body.names.push(name);
            return after;
        }
        let line = next_line(words, at).min(end);
        let after = (at..line).find(|&at| self.kind(at) == Some(Kind::Semicolon)).unwrap_or(line);
        if start < at || self.kind(line + 1) == Some(Kind::Indent) {
            class.can_go = false;
            return after_block(words, header_end(words, at)).min(end);
        }
        let is_alone = after == at + 1;
        class.can_go &= match self.kind(at) {
            Some(Kind::Str | Kind::Pass | Kind::Ellipsis) if is_alone => true,
            Some(Kind::Name) if self.text(at) == "__slots__" && self.kind(at + 1) == Some(Kind::Assign) => {
                let texts = (at + 2..after).filter(|&at| self.kind(at) == Some(Kind::Str));
                let is_name = |slot: &&str| {
                    slot.starts_with(|c: char| c == '_' || c.is_alphabetic()) && slot.chars().all(is_word)
                };
                let before = body.slots.len();
                body.slots.extend(texts.map(|at| self.text(at).trim_matches(['"', '\''])));
                self.literal(at + 2, false) == Some(after) && body.slots[before..].iter().all(is_name)
            }
            Some(Kind::Name) if self.text(at) == "__hash__" => {
                self.kind(at + 1) == Some(Kind::Assign) && self.kind(at + 2) == Some(Kind::NoneValue) && after == at + 3
            }
            _ => self.assignment(at..after),
        };
        let has_value = self.at_level(at..after, Kind::Assign).is_some();
        body.names.extend((has_value && self.kind(at) == Some(Kind::Name)).then(|| self.text(at)));
        after
    }

    /// Whether a class of the library does nothing when somebody makes a class below it.
    pub fn is_calm_base(&self, at: usize) -> bool {
        let Some((path, end)) = self.known.path(at) else { return false };
        if self.is_plain_base(at) {
            return CALM.contains(&&path[..]) || is_exception(&path);
        }
        matches!(&path[..], "typing.Generic" | "typing.Protocol") && self.are_type_variables(end)
    }

    /// Whether everything in these brackets is another type variable.
    fn are_type_variables(&self, open: usize) -> bool {
        let mut names = vec![];
        self.known.reader.arguments(open).into_iter().all(|words| {
            let name = self.text(words.start);
            let is_new = words.len() == 1 && !names.contains(&name);
            names.push(name);
            is_new
                && matches!(self.known.set(name)[..], [place] if self.known.has(name, words.start)
                && self.known.path(place + 2).is_some_and(|(path, end)| {
                    matches!(&path[..], "typing.ParamSpec" | "typing.TypeVar")
                        && self.kind(end) == Some(Kind::OpenParen)
                }))
        })
    }

    /// Whether a class of the library never calls or lists the methods of a class below it.
    pub fn is_silent_base(&self, at: usize) -> bool {
        self.known.path(at).is_some_and(|(path, _)| {
            matches!(&path[..], "abc.ABC" | "builtins.object" | "typing.Generic") || is_exception(&path)
        })
    }
}

fn is_exception(path: &str) -> bool {
    path.strip_prefix("builtins.").is_some_and(|name| Symbols::new(0).known(name).is_exception())
}

fn is_word(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}
