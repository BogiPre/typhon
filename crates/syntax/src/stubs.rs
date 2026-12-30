//! Types that a package has in a file of their own: `tools.pyi` next to `tools.py`, or in another
//! package such as `types-requests`.
//!
//! They are written into the code, as if its author had done that. Only types that say something
//! exact are taken, and only for what has none yet. For the rest, the checker looks at the code.

use crate::examples::header_end;
use crate::imports::{Imported, import_at};
use crate::parser::settled::after_block;
use crate::texts::{Reader, closing};
use crate::token::Kind;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Range;
use typhon_base::Source;

const PLAIN: &[&str] = &["None", "bool", "bytearray", "bytes", "complex", "float", "int", "memoryview", "range", "str"];
/// These only say something exact with types in brackets.
const GENERIC: &[&str] = &["dict", "frozenset", "list", "set", "tuple"];
const FROM_ABC: &[&str] = &[
    "AsyncIterable",
    "AsyncIterator",
    "Awaitable",
    "Callable",
    "Collection",
    "Generator",
    "Iterable",
    "Iterator",
    "Mapping",
    "MutableMapping",
    "MutableSequence",
    "Sequence",
];
const FROM_TYPING: &[&str] = &["Dict", "FrozenSet", "List", "Optional", "Set", "Tuple", "Union"];

/// The parts of a function that can have types.
struct Function<'a> {
    params: Vec<Param<'a>>,
    /// The `)` after them.
    close: usize,
    result: Option<Range<usize>>,
    is_async: bool,
}

struct Param<'a> {
    name: &'a str,
    /// The token of the name.
    at: usize,
    ty: Option<Range<usize>>,
    /// Whether it is `None` if nobody passes it.
    can_miss: bool,
}

/// What a file defines, by names like `Stack.push`.
#[derive(Default)]
struct Definitions<'a> {
    functions: HashMap<String, Function<'a>>,
    /// Functions with several signatures. No single one is right for them.
    several: HashSet<String>,
    /// The declared types of variables.
    variables: HashMap<String, Range<usize>>,
    /// The first token of the first assignment to a variable without a type.
    assigned: HashMap<String, usize>,
    /// The names that a file imports, and its classes, each with where it comes from, such as
    /// `typing.List`. This is empty for its own classes.
    known: HashMap<&'a str, String>,
}

/// The text of a file with the types from its stub, if that adds any.
pub fn with_types(text: &str, stub: &str) -> Option<String> {
    let (source, stub) = (Source::new("", text.to_string()), Source::new("", stub.to_string()));
    let (code, types) = (Reader::new(&source, Source::MAIN)?, Reader::new(&stub, Source::MAIN)?);
    let mut own = Definitions::default();
    own.read(&code, 0..code.words.len(), "");
    let mut found = Definitions::default();
    found.read(&types, 0..types.words.len(), "");

    let mut imports: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let mut edits: Vec<(u32, String)> = vec![];
    let mut add = |after: usize, start: &str, ty: &Range<usize>, can_miss: bool| {
        if let Some(needed) = needed(&types, ty, &own.known, &found.known) {
            needed.into_iter().for_each(|(module, name)| _ = imports.entry(module).or_default().insert(name));
            // Many stubs only say what a variable has after somebody has set it.
            let mut depth = 0;
            let mut is_none = |at: usize| {
                match types.kind(at) {
                    Some(Kind::OpenBracket) => depth += 1,
                    Some(Kind::CloseBracket) => depth -= 1,
                    kind => return depth == 0 && kind == Some(Kind::NoneValue),
                }
                false
            };
            let has_none = types.text(ty.start) == "Optional" || ty.clone().any(&mut is_none);
            let none = if can_miss && !has_none { " | None" } else { "" };
            edits.push((code.words[after].hi, format!("{start}{}{none}", stub.snippet(types.span(ty)))));
        }
    };
    for (name, function) in &own.functions {
        let Some(typed) = found.functions.get(name).filter(|_| !found.several.contains(name)) else { continue };
        for param in function.params.iter().filter(|param| param.ty.is_none()) {
            if let Some(ty) =
                typed.params.iter().find(|typed| typed.name == param.name).and_then(|typed| typed.ty.as_ref())
            {
                add(param.at, ": ", ty, param.can_miss);
            }
        }
        if let (None, Some(ty)) = (&function.result, typed.result_of(&types, function.is_async)) {
            add(function.close, " -> ", &ty, false);
        }
    }
    for (name, &at) in &own.assigned {
        if let Some(ty) = found.variables.get(name) {
            let is_none = code.kind(at + 2) == Some(Kind::NoneValue) && code.kind(at + 3) == Some(Kind::Newline);
            add(at, ": ", ty, is_none);
        }
    }
    if edits.is_empty() {
        return None;
    }
    let lines = imports
        .into_iter()
        .map(|(module, names)| format!("from {module} import {}\n", names.into_iter().collect::<Vec<_>>().join(", ")));
    let lines: String = lines.collect();
    edits.push((first_statement(&code), lines));
    edits.sort_unstable();
    let (mut all, mut done) = (String::new(), 0);
    let start = source.range(Source::MAIN).start;
    for (at, more) in edits {
        all += &text[done..at as usize - start];
        all += &more;
        done = at as usize - start;
    }
    Some(all + &text[done..])
}

type Origins<'a> = HashMap<&'a str, String>;

/// The imports that a type needs in a file with these names. `None` if it is too vague, or if a name
/// in it isn't there or means something else.
fn needed<'a>(
    stub: &Reader<'a>,
    ty: &Range<usize>,
    own: &Origins,
    theirs: &Origins,
) -> Option<Vec<(&'static str, &'a str)>> {
    let mut all = vec![];
    for at in ty.clone() {
        let text = stub.text(at);
        let has_arguments = at + 1 < ty.end && stub.kind(at + 1) == Some(Kind::OpenBracket);
        let module = match stub.kind(at)? {
            Kind::Bar | Kind::OpenBracket | Kind::CloseBracket | Kind::Comma | Kind::Ellipsis | Kind::NoneValue => {
                continue;
            }
            Kind::Name if FROM_ABC.contains(&text) && has_arguments => "collections.abc",
            Kind::Name if FROM_TYPING.contains(&text) && has_arguments => "typing",
            Kind::Name => match (own.get(text), theirs.get(text)) {
                (None, None) if PLAIN.contains(&text) || GENERIC.contains(&text) && has_arguments => continue,
                (Some(own), Some(other)) if own == other && !is_general(own) => continue,
                _ => return None,
            },
            _ => return None,
        };
        // Both could have a class of their own with that name.
        if !theirs.get(text).is_some_and(|origin| is_general(origin)) {
            return None;
        }
        match own.get(text) {
            None => all.push((module, text)),
            Some(origin) if is_general(origin) => {}
            Some(_) => return None,
        }
    }
    Some(all)
}

/// Whether something comes from the modules of Python that are only about types.
fn is_general(origin: &str) -> bool {
    ["typing.", "typing_extensions.", "collections.abc."].iter().any(|module| origin.starts_with(module))
}

/// Where the first statement starts that isn't a docstring or about the future.
fn first_statement(code: &Reader) -> u32 {
    let mut at = 0;
    loop {
        let is_remark = matches!(code.kind(at), Some(Kind::Str | Kind::Newline));
        if !is_remark && !(code.kind(at) == Some(Kind::From) && code.text(at + 1) == "__future__") {
            return code.words.get(at).map_or(0, |word| word.lo);
        }
        at +=
            code.words[at..].iter().position(|word| word.kind == Kind::Newline).map_or(code.words.len(), |end| end + 1);
    }
}

impl<'a> Definitions<'a> {
    /// Reads the statements between these tokens, which are in the class `outer`.
    fn read(&mut self, code: &Reader<'a>, words: Range<usize>, outer: &str) {
        let mut at = words.start;
        while at < words.end {
            let end =
                code.words[at..].iter().position(|word| word.kind == Kind::Newline).map_or(words.end, |end| at + end);
            let is_async = code.kind(at) == Some(Kind::Async);
            let start = at + usize::from(is_async);
            let name = |at: usize| format!("{outer}{}", code.text(at));
            match code.kind(start) {
                Some(Kind::Def) => {
                    let after = after_block(&code.words, header_end(&code.words, start));
                    // Type parameters stand before the others.
                    let open = (start + 2..after).find(|&at| code.kind(at) == Some(Kind::OpenParen));
                    if let Some(open) = open {
                        let function = Function::new(code, open, is_async);
                        if code.text(start + 1) == "__init__" {
                            self.attributes(code, open..after, outer);
                        }
                        if self.functions.insert(name(start + 1), function).is_some() {
                            self.several.insert(name(start + 1));
                        }
                    }
                    at = after;
                    continue;
                }
                Some(Kind::Class) => {
                    let after = after_block(&code.words, header_end(&code.words, start));
                    if outer.is_empty() {
                        self.known.insert(code.text(start + 1), String::new());
                    }
                    let body = code.words[start..after].iter().position(|word| word.kind == Kind::Indent);
                    if let Some(body) = body {
                        self.read(code, start + body + 1..after, &format!("{}.", name(start + 1)));
                    }
                    at = after;
                    continue;
                }
                Some(Kind::Import | Kind::From) if outer.is_empty() => {
                    for import in import_at(&code.words, start) {
                        let module = ".".repeat(import.dots) + &import.module(|at| code.text(at));
                        let origin = |name: &Imported| format!("{module}.{}", code.text(name.original));
                        self.known.extend(import.names.iter().map(|name| (code.text(name.name), origin(name))));
                    }
                }
                Some(Kind::Name) if code.kind(start + 1) == Some(Kind::Colon) => {
                    let ends = (start + 2..end).find(|&at| code.kind(at) == Some(Kind::Assign)).unwrap_or(end);
                    self.variables.insert(name(start), start + 2..ends);
                }
                Some(Kind::Name) if outer.is_empty() && code.kind(start + 1) == Some(Kind::Assign) => {
                    self.assigned.entry(name(start)).or_insert(start);
                }
                _ => {}
            }
            at = end + 1;
        }
    }

    /// Finds the attributes that an `__init__` sets.
    fn attributes(&mut self, code: &Reader<'a>, words: Range<usize>, outer: &str) {
        let starts = |at: usize| matches!(code.kind(at - 1), Some(Kind::Newline | Kind::Indent | Kind::Dedent));
        for at in words.filter(|&at| starts(at) && code.text(at) == "self" && code.kind(at + 1) == Some(Kind::Dot)) {
            if code.kind(at + 3) == Some(Kind::Assign) {
                self.assigned.entry(format!("{outer}{}", code.text(at + 2))).or_insert(at + 2);
            }
        }
    }
}

impl<'a> Function<'a> {
    fn new(code: &Reader<'a>, open: usize, is_async: bool) -> Function<'a> {
        let mut params = vec![];
        for param in code.arguments(open) {
            let stars = matches!(code.kind(param.start), Some(Kind::Star | Kind::StarStar));
            let at = param.start + usize::from(stars);
            if at >= param.end || code.kind(at) != Some(Kind::Name) {
                continue;
            }
            let is_typed = at + 1 < param.end && code.kind(at + 1) == Some(Kind::Colon);
            let end = param.clone().find(|&at| code.kind(at) == Some(Kind::Assign)).unwrap_or(param.end);
            let can_miss = code.kind(end + 1) == Some(Kind::NoneValue) && end + 2 == param.end;
            params.push(Param { name: code.text(at), at, ty: is_typed.then_some(at + 2..end), can_miss });
        }
        let close = closing(&code.words, open);
        let colon = (close..code.words.len()).find(|&at| code.kind(at) == Some(Kind::Colon)).unwrap_or(close);
        let result = (code.kind(close + 1) == Some(Kind::Arrow)).then_some(close + 2..colon);
        Function { params, close, result, is_async }
    }

    /// What it returns, as the code of the function has to say it. `def f() -> Awaitable[int]` in a
    /// stub can be `async def f() -> int` in the code.
    fn result_of(&self, stub: &Reader, is_async: bool) -> Option<Range<usize>> {
        let ty = self.result.clone()?;
        match (self.is_async, is_async, stub.text(ty.start)) {
            (false, true, "Awaitable") => Some(ty.start + 2..ty.end - 1),
            (false, true, name) => name.starts_with("Async").then_some(ty),
            (true, false, _) => None,
            _ => Some(ty),
        }
    }
}
