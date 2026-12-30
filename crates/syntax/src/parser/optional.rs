//! Imports that a program allows to fail.
//!
//! `try: import numpy` with an `except ImportError` asks what is installed. That is known here, so
//! the imports are read as if there were no `try`, and of the handlers only the one that runs.

use super::*;
use crate::examples::{header_end, next_line};
use crate::harmless::Harmless;
use crate::meanings::Meanings;
use crate::texts::{Reader, scopes, starts_statement};
use settled::{after_block, changes};
use std::collections::HashMap;
use std::ops::Range;

/// Why an import fails in a way that a program can handle.
pub(super) enum Absent {
    /// The first part of its name that isn't there.
    Module(String),
    /// The module is there, but it has no such name. What Python says then has the path of a file
    /// of its own in it, if the module is one of Python's.
    Name(Option<Missing>),
}

/// What an `ImportError` has.
pub(super) struct Missing {
    pub text: String,
    pub module: String,
    /// The file that lacks a name, if that is what is missing. A folder has none.
    pub path: Option<Option<String>>,
}

/// One `except` for imports.
#[derive(Clone)]
pub struct Handler {
    /// Its words.
    all: Range<usize>,
    /// Whether it handles a missing module, and a missing name in a module.
    takes: [bool; 2],
    /// Whether nothing in it can fail or look at the error.
    is_quiet: bool,
    /// Whether nothing after the `try` runs once this did.
    leaves: bool,
}

impl Handler {
    fn takes(&self, absent: &Absent) -> bool {
        self.takes[usize::from(matches!(absent, Absent::Name(_)))]
    }
}

/// Whether imports can be all of the block that starts here, by a short look at it.
pub(super) fn may_be_optional(source: &Source, block: u32) -> bool {
    let lines = source.padded()[block as usize..].lines().map(str::trim_start);
    let first = { lines }.find(|line| !line.is_empty() && !line.starts_with('#'));
    first.is_some_and(|line| ["import ", "from ", "pass"].iter().any(|word| line.starts_with(word)))
}

/// A `try` that only imports something.
#[derive(Clone)]
pub struct Optional {
    /// Its words, with everything that belongs to it.
    all: Range<usize>,
    handlers: Vec<Handler>,
}

/// Each `try` that only imports something, by its place.
pub(super) fn optional_imports(meanings: &Meanings) -> HashMap<u32, Optional> {
    let words = &meanings.reader.words;
    let functions = scopes(words);
    let starts = (0..words.len()).filter(|&at| words[at].kind == Kind::Try && starts_statement(words, at));
    let found = starts.filter_map(|start| Some((words[start].lo, optional(meanings, start)?)));
    let is_same = |one: &Optional| {
        let handlers: Vec<_> = one.handlers.iter().map(|handler| handler.all.clone()).collect();
        !changes(meanings, &functions, &handlers)
    };
    found.filter(|(_, one)| is_same(one)).collect()
}

fn optional(meanings: &Meanings, start: usize) -> Option<Optional> {
    let (reader, words) = (meanings.reader, &meanings.reader.words);
    let end = after_block(words, start + 2);
    let mut at = start + 2;
    while at < end {
        at = match words[at].kind {
            Kind::Newline | Kind::Indent | Kind::Dedent | Kind::Pass => at + 1,
            Kind::Import | Kind::From => next_line(words, at),
            // Setting a name to something simple can't fail.
            Kind::Name if is_plain(meanings, at) => next_line(words, at),
            _ => return None,
        };
    }
    let (mut at, mut found) = (end, vec![]);
    while reader.kind(at) == Some(Kind::Except) {
        let (first, body, mut has_name) = (at, header_end(words, at), false);
        at += 1;
        // An `except` without classes handles everything.
        let mut takes = [at + 1 == body; 2];
        while at + 1 < body {
            at = match words[at].kind {
                Kind::OpenParen | Kind::CloseParen | Kind::Comma => at + 1,
                Kind::As => {
                    has_name = true;
                    at + 2
                }
                _ => {
                    let (path, end) = meanings.path(at)?;
                    let name = path.strip_prefix("builtins.")?;
                    let of_both = matches!(name, "BaseException" | "Exception" | "ImportError");
                    takes = [takes[0] | of_both | (name == "ModuleNotFoundError"), takes[1] | of_both];
                    end
                }
            };
        }
        at = after_block(words, body);
        found.push(Handler {
            all: first..at,
            takes,
            is_quiet: !has_name && is_quiet(meanings, body..at),
            leaves: leaves(words, body..at),
        });
    }
    if reader.kind(at) == Some(Kind::Else) {
        at = after_block(words, at + 2);
    }
    let is_all = reader.kind(at) != Some(Kind::Finally) && found.iter().any(|handler| handler.takes[0]);
    is_all.then_some(Optional { all: start..at, handlers: found })
}

/// Whether the last statement of a block goes somewhere else.
fn leaves(words: &[Token], block: Range<usize>) -> bool {
    let mut level = 0;
    let mut last = Kind::Pass;
    for at in block.clone() {
        level += (words[at].kind == Kind::Indent) as i32 - (words[at].kind == Kind::Dedent) as i32;
        let is_inner = level > (words[block.start].kind == Kind::Newline) as i32;
        let is_end = matches!(words[at].kind, Kind::Newline | Kind::Indent | Kind::Dedent);
        if !is_inner && !is_end && (at == block.start || starts_statement(words, at)) {
            last = words[at].kind;
        }
    }
    matches!(last, Kind::Return | Kind::Raise | Kind::Continue | Kind::Break)
}

/// The words from here to the end of the block around them.
fn rest(words: &[Token], from: usize) -> Range<usize> {
    let mut level = 0;
    let is_end = |word: &Token| {
        level += (word.kind == Kind::Indent) as i32 - (word.kind == Kind::Dedent) as i32;
        level < 0
    };
    from..words[from..].iter().position(is_end).map_or(words.len(), |length| from + length)
}

/// Whether a line only gives names something plain, or what another name has.
fn is_plain(meanings: &Meanings, at: usize) -> bool {
    let (reader, end) = (meanings.reader, next_line(&meanings.reader.words, at));
    let is_copy = reader.kind(at + 1) == Some(Kind::Assign) && reader.kind(at + 2) == Some(Kind::Name) && at + 3 == end;
    is_copy || Harmless { known: meanings }.assignment(at..end)
}

/// Whether some statements can't fail, and don't look at the error that they handle.
fn is_quiet(meanings: &Meanings, within: Range<usize>) -> bool {
    let words = &meanings.reader.words;
    let mut at = within.start;
    while at < within.end {
        at = match words[at].kind {
            Kind::Newline | Kind::Indent | Kind::Dedent | Kind::Semicolon | Kind::Pass | Kind::Str => at + 1,
            Kind::Import | Kind::From => next_line(words, at),
            Kind::Name if is_plain(meanings, at) => next_line(words, at),
            // The library's own decorators can't fail.
            Kind::At if meanings.path(at + 1).is_some() => next_line(words, at),
            Kind::Async => at + 1,
            Kind::Def | Kind::Class => {
                let end = after_block(words, header_end(words, at));
                if calls(words, at..end) {
                    return false;
                }
                end
            }
            // Another import that can fail.
            Kind::Try | Kind::Else => at + 2,
            Kind::Except if !words[at..header_end(words, at)].iter().any(|word| word.kind == Kind::As) => {
                header_end(words, at)
            }
            _ => return false,
        };
    }
    true
}

/// Whether making a function or a class calls something.
fn calls(words: &[Token], within: Range<usize>) -> bool {
    let bodies = scopes(&words[..within.end]);
    let is_later = |at: usize| bodies.iter().any(|function| function.body.contains(&at));
    let is_call = |at: usize| {
        words[at].kind == Kind::OpenParen
            && matches!(words[at - 1].kind, Kind::Name | Kind::CloseParen | Kind::CloseBracket)
            && !matches!(words[at - 2].kind, Kind::Def | Kind::Class)
    };
    within.clone().skip(2).any(|at| is_call(at) && !is_later(at))
}

impl Parser<'_> {
    /// Reads a `try` that only imports something, with an `except ImportError` for the case that
    /// it isn't there. Otherwise nothing happens.
    pub(super) fn optional_import(&mut self) -> Result<bool> {
        if self.in_library || self.shown.is_some() || !may_be_optional(self.source, self.ahead.hi) {
            return Ok(false);
        }
        let lo = self.tok.lo;
        let Some(Optional { all, handlers }) = self.settled().imports.get(&lo).cloned() else { return Ok(false) };
        let start = self.next_stmt();
        self.advance();
        self.advance();
        let mut missing = None;
        while !self.is(Kind::Except) {
            match self.tok.kind {
                Kind::Indent | Kind::Dedent | Kind::Newline => _ = self.advance(),
                _ if missing.is_some() => self.pass_import(),
                Kind::Import | Kind::From => {
                    let lo = self.tok.lo;
                    missing = self.fallible_import(&handlers)?.map(|(absent, problem)| (absent, problem, lo));
                    if missing.is_none() {
                        self.end_of_line()?;
                    }
                }
                _ => self.simple_line()?,
            }
        }
        let has_all = missing.is_none();
        let mut leaves = false;
        if let Some((absent, problem, lo)) = missing {
            let handler = handlers.iter().position(|handler| handler.takes(&absent)).unwrap_or(handlers.len());
            let taken = &handlers[handler];
            leaves = self.in_function && taken.leaves;
            let after = |words: &[Token]| if leaves { rest(words, all.end) } else { all.end..all.end };
            let import = |words: &[Token]| words.partition_point(|word| word.lo < lo);
            let parts = |words: &[Token]| vec![import(words)..taken.all.start, taken.all.end..all.end, after(words)];
            if self.needs(parts) {
                return Err(problem);
            }
            for _ in 0..handler {
                self.pass_branch();
            }
            if taken.is_quiet {
                self.pass_header();
                self.lines_here("except")?;
            } else {
                self.handle(absent, problem)?;
            }
        }
        while self.is(Kind::Except) {
            self.pass_branch();
        }
        if self.is(Kind::Else) && has_all {
            self.advance();
            self.lines_here("else")?;
        } else if self.is(Kind::Else) {
            self.pass_branch();
        }
        if leaves {
            self.pass_rest();
        }
        self.at_least_pass(start);
        Ok(true)
    }

    /// Whether the function around some words would be another one without them.
    fn needs(&self, parts: impl Fn(&[Token]) -> Vec<Range<usize>>) -> bool {
        self.in_function
            && Reader::new(self.source, self.file).is_some_and(|reader| {
                let meanings = Meanings::new(self.source, self.file, &reader);
                changes(&meanings, &scopes(&reader.words), &parts(&reader.words))
            })
    }

    /// Reads an import. Returns what it misses, if one of these handles that. What it brought in
    /// before that stays.
    fn fallible_import(&mut self, handlers: &[Handler]) -> Result<Option<(Absent, Box<Diagnostic>)>> {
        let (file, outer) = (self.file, std::mem::replace(&mut self.is_tried, true));
        self.absent = None;
        let result = self.import();
        self.is_tried = outer;
        match (result, self.absent.take()) {
            (Ok(()), _) => Ok(None),
            // An imported file can miss something too, but what it did before that counts.
            (Err(problem), Some(absent)) if self.file == file && handlers.iter().any(|one| one.takes(&absent)) => {
                self.pass_import();
                Ok(Some((absent, problem)))
            }
            (Err(problem), _) => Err(problem),
        }
    }

    /// Reads a handler that can look at the error, so the error has to be there.
    fn handle(&mut self, absent: Absent, problem: Box<Diagnostic>) -> Result<()> {
        let span = problem.main.span;
        let missing = match absent {
            Absent::Module(module) if problem.code == "E0305" => self.without_module(module),
            Absent::Module(_) => return Err(problem),
            Absent::Name(Some(missing)) => missing,
            Absent::Name(None) => return unsupported("handling the error for this name is", span),
        };
        self.need_prelude()?;
        let id = self.open();
        self.raise_missing(missing, span);
        let handlers = self.next_stmt();
        self.handler(true)?;
        let other = self.next_stmt();
        self.close(id, StmtKind::Try { handlers, other, last: other });
        Ok(())
    }

    /// What Python says about a module that isn't there.
    fn without_module(&self, module: String) -> Missing {
        let around = module.rsplit_once('.').and_then(|(around, _)| Some((around, self.source.module(around)?)));
        let text = match around {
            Some((around, file)) if !self.source.files()[file].is_package => {
                format!("No module named '{module}'; '{around}' is not a package")
            }
            _ => format!("No module named '{module}'"),
        };
        Missing { text, module, path: None }
    }

    /// Raises the error of an import that fails.
    fn raise_missing(&mut self, missing: Missing, at: Span) {
        // Nobody can have a variable with this name.
        let error = Name { sym: self.tree.symbols.fresh("import"), at: at.lo };
        let class = if missing.path.is_some() { Sym::IMPORT_ERROR } else { Sym::MODULE_NOT_FOUND_ERROR };
        let id = self.open();
        let text = self.text(missing.text.into(), at.lo);
        let value = self.call_with(class, &[text], at.lo);
        self.close(id, StmtKind::Assign { target: error, value });
        for (part, text) in [("name", Some(Some(missing.module))), ("path", missing.path)] {
            let Some(text) = text else { continue };
            let id = self.open();
            let value = match text {
                Some(text) => self.text(text.into(), at.lo),
                None => self.add(Expr::NoneValue, at.lo),
            };
            let object = self.add(Expr::Name(error.sym), at.lo);
            let name = self.tree.symbols.known(part);
            let place = self.add(Expr::Attribute { object, name }, at.lo);
            self.close(id, StmtKind::Put { place, value });
        }
        let id = self.open();
        let value = Some(self.add(Expr::Name(error.sym), at.lo));
        self.close(id, StmtKind::Raise { value, cause: None });
        self.tree.stmt_spans[id.0 as usize] = at;
    }

    /// Reads an import. In a function of an installed package, one that fails is no mistake of the
    /// user. The function fails when it gets there, as in Python, and often it never does. The
    /// answer is whether that is so, for an import that starts a line.
    pub(super) fn import_fails(&mut self) -> Result<bool> {
        let lo = self.tok.lo;
        self.absent = None;
        let Err(problem) = self.import() else { return Ok(false) };
        let is_here = self.in_function && self.source.files()[self.file].is_installed;
        // Python does find a module that isn't Python, so nothing may say that it is missing.
        let module = match self.absent.take() {
            Some(Absent::Module(module)) if is_here && problem.code == "E0305" => module,
            _ => return Err(problem),
        };
        let before = &self.source.padded()[self.source.range(self.file).start..lo as usize];
        let starts_line = before.rsplit('\n').next().is_some_and(|line| line.trim().is_empty());
        let part = |words: &[Token]| {
            let at = words.partition_point(|word| word.lo < lo);
            vec![if starts_line { rest(words, at) } else { at..next_line(words, at) }]
        };
        if self.needs(part) {
            return Err(problem);
        }
        self.need_prelude()?;
        self.raise_missing(self.without_module(module), problem.main.span);
        self.pass_import();
        Ok(starts_line)
    }

    /// Goes to the end of an import that fails.
    fn pass_import(&mut self) {
        let has_known = std::mem::replace(&mut self.has_known, false);
        while !matches!(self.tok.kind, Kind::Newline | Kind::End | Kind::Error) {
            self.advance();
        }
        self.has_known = has_known;
        self.join_known();
    }
}
