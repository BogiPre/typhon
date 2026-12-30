//! Branches that are settled before a program runs.
//!
//! `if sys.version_info >= (3, 11):` asks about Python or the system. That is known here, so only
//! the branch that runs is read, as if there were no `if`. The others can need things that don't
//! exist.

use super::optional::{Optional, optional_imports};
use super::*;
use crate::examples::header_end;
use crate::grammar;
use crate::meanings::Meanings;
use crate::texts::{Reader, Scope, bindings, end_of_block, scopes, starts_statement};
use std::cell::OnceCell;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

/// The version of Python that programs find. The last part stands for the texts at its end, which
/// make it longer than any version that somebody compares it with.
const VERSION: [i64; 4] = [3, 15, 3, 0];

const PLATFORM: &str = if cfg!(windows) {
    "win32"
} else if cfg!(target_os = "macos") {
    "darwin"
} else {
    "linux"
};

/// What code asks for, and the answer.
const FACTS: [(&str, &str); 4] = [
    ("sys.platform", PLATFORM),
    ("os.name", if cfg!(windows) { "nt" } else { "posix" }),
    ("sys.implementation.name", "cpython"),
    ("platform.python_implementation", "CPython"),
];

/// What is settled in a file before the program runs.
#[derive(Default)]
pub struct Settled {
    /// The answers of tests, by the place of their `if` or `elif`.
    pub tests: HashMap<u32, bool>,
    /// The imports that can fail, by the place of their `try`.
    pub imports: HashMap<u32, Optional>,
}

/// The value of a part of a test.
#[derive(Clone, PartialEq)]
enum Value {
    Truth(bool),
    Number(i64),
    Numbers(Vec<i64>),
    Text(String),
    Texts(Vec<String>),
    /// A list or a set of texts, which only `in` can use.
    Several(Vec<String>),
}

/// Whether the answer of the test after this `if` or `elif` can be known, by a short look at it.
/// Most tests are about something else.
fn may_be_known(source: &Source, file: usize, at: u32) -> bool {
    const PARTS: [&str; 7] = ["version_info", "platform", "implementation", "TYPE_CHECKING", "\"nt\"", "'nt'", "posix"];
    const LONGEST: usize = 400;
    let rest = &source.padded()[at as usize..];
    let rest = &rest[..rest.floor_char_boundary(LONGEST)];
    let test = &rest[..rest.find(":\n").unwrap_or(rest.len())];
    PARTS.iter().any(|part| test.contains(part)) || file != Source::MAIN && test.contains("__name__")
}

/// The tests in a file whose answers are known before the program runs, by the place of their `if`
/// or `elif`.
pub fn known_tests(meanings: &Meanings, source: &Source, file: usize) -> HashMap<u32, bool> {
    let mut found = HashMap::new();
    let words = &meanings.reader.words;
    let functions = scopes(words);
    // Python refuses a mistake in a branch that never runs too. The parser says what it is.
    let mistake = OnceCell::new();
    let mistake = || *mistake.get_or_init(|| grammar::mistake(source, words));
    for start in (0..words.len()).filter(|&at| words[at].kind == Kind::If && starts_statement(words, at)) {
        // All branches, and the answers of their tests.
        let (mut branches, mut answers, mut at) = (vec![], vec![], start);
        loop {
            let (kind, body) = (words[at].kind, header_end(words, at));
            let mut test =
                Test { meanings, module: &source.files()[file].module, at: at + 1, end: body - 1, asks: false };
            let answer = if kind != Kind::Else && may_be_known(source, file, words[at].lo) {
                test.either().filter(|_| test.asks && test.at == test.end)
            } else {
                None
            };
            branches.push(at..after_block(words, body));
            answers.push(answer);
            at = branches.last().map_or(at, |branch| branch.end);
            if kind == Kind::Else || !words.get(at).is_some_and(|word| matches!(word.kind, Kind::Elif | Kind::Else)) {
                break;
            }
        }
        if answers.iter().all(Option::is_none) {
            continue;
        }
        let taken = answers.iter().position(|answer| *answer == Some(true)).unwrap_or(branches.len());
        let is_skipped = |&(index, _): &(usize, &Range<usize>)| index > taken || answers[index] == Some(false);
        let skipped: Vec<_> =
            branches.iter().enumerate().filter(is_skipped).map(|(_, branch)| branch.clone()).collect();
        let is_wrong = |branch: &Range<usize>| mistake().is_some_and(|at| (branch.start..=branch.end).contains(&at));
        if !skipped.iter().any(is_wrong) && !changes(meanings, &functions, &skipped) {
            let known = branches.iter().zip(answers);
            found.extend(known.filter_map(|(branch, answer)| Some((words[branch.start].lo, answer?))));
        }
    }
    found
}

/// Whether branches that never run still say something about the function around them: that it is a
/// generator, or that a name is a variable of its own or one from outside.
pub(super) fn changes(meanings: &Meanings, functions: &[Scope], skipped: &[Range<usize>]) -> bool {
    let (reader, words) = (meanings.reader, &meanings.reader.words);
    let is_around = |function: &&Scope| skipped.first().is_some_and(|part| function.body.contains(&part.start));
    let Some(function) = functions.iter().rfind(is_around) else { return false };
    let is_here = |at: usize| {
        functions.iter().rfind(|inner| inner.body.contains(&at)).is_some_and(|inner| inner.body == function.body)
    };
    let is_skipped = |at: usize| skipped.iter().any(|branch| branch.contains(&at));
    let says = |at: usize| matches!(words[at].kind, Kind::Yield | Kind::Global | Kind::Nonlocal) && is_here(at);
    if skipped.iter().flat_map(Range::clone).any(says) {
        return true;
    }
    let all = bindings(words, function.body.clone());
    let (dead, live): (Vec<_>, Vec<_>) = all.iter().map(|binding| binding.name).partition(|&at| is_skipped(at));
    let params = meanings.owners.params_at(function.body.start);
    let live: HashSet<&str> = live.into_iter().map(|at| reader.text(at)).chain(params).collect();
    let only: HashSet<&str> = dead.into_iter().map(|at| reader.text(at)).filter(|name| !live.contains(name)).collect();
    function.body.clone().any(|at| meanings.owners.is_variable(at) && !is_skipped(at) && only.contains(reader.text(at)))
}

/// Works out a test from its words.
struct Test<'t, 'r, 'a> {
    meanings: &'t Meanings<'r, 'a>,
    /// The name of the file as a module. The program itself has none.
    module: &'t str,
    at: usize,
    end: usize,
    /// Whether it asks for anything that is known here. `if False:` and the like stay as they are.
    asks: bool,
}

impl<'a> Test<'_, '_, 'a> {
    fn kind(&self) -> Option<Kind> {
        self.meanings.reader.kind(self.at).filter(|_| self.at < self.end)
    }

    fn eat(&mut self, kind: Kind) -> bool {
        let found = self.kind() == Some(kind);
        self.at += usize::from(found);
        found
    }

    fn next_text(&mut self) -> &'a str {
        self.at += 1;
        self.meanings.reader.text(self.at - 1)
    }

    fn either(&mut self) -> Option<bool> {
        let mut result = self.both()?;
        while self.eat(Kind::Or) {
            result |= self.both()?;
        }
        Some(result)
    }

    fn both(&mut self) -> Option<bool> {
        let mut result = self.single()?;
        while self.eat(Kind::And) {
            result &= self.single()?;
        }
        Some(result)
    }

    fn single(&mut self) -> Option<bool> {
        if self.eat(Kind::Not) { self.single().map(|result| !result) } else { self.comparison() }
    }

    fn comparison(&mut self) -> Option<bool> {
        let mut left = self.value()?;
        let mut result = None;
        while let Some(kind) = self.kind().filter(|kind| !matches!(kind, Kind::And | Kind::Or | Kind::CloseParen)) {
            self.at += 1;
            let is_not_in = kind == Kind::Not;
            if is_not_in && !self.eat(Kind::In) {
                return None;
            }
            let right = self.value()?;
            let holds = if is_not_in || kind == Kind::In {
                let is_in = match (&left, &right) {
                    (Value::Text(part), Value::Text(whole)) => whole.contains(part),
                    (Value::Text(one), Value::Texts(all) | Value::Several(all)) => all.contains(one),
                    (Value::Number(one), Value::Numbers(all)) => all.contains(one),
                    _ => return None,
                };
                is_in != is_not_in
            } else {
                let order = match (&left, &right) {
                    (Value::Number(left), Value::Number(right)) => left.cmp(right),
                    (Value::Numbers(left), Value::Numbers(right)) => left.cmp(right),
                    (Value::Text(left), Value::Text(right)) => left.cmp(right),
                    _ => return None,
                };
                match kind {
                    Kind::EqEq => order == Ordering::Equal,
                    Kind::NotEq => order != Ordering::Equal,
                    Kind::Less => order == Ordering::Less,
                    Kind::LessEq => order != Ordering::Greater,
                    Kind::Greater => order == Ordering::Greater,
                    Kind::GreaterEq => order != Ordering::Less,
                    _ => return None,
                }
            };
            result = Some(result.unwrap_or(true) && holds);
            left = right;
        }
        match left {
            Value::Truth(truth) if result.is_none() => Some(truth),
            _ => result,
        }
    }

    fn value(&mut self) -> Option<Value> {
        match self.kind()? {
            Kind::Name => self.fact(),
            Kind::Int => Some(Value::Number(self.next_text().parse().ok()?)),
            Kind::Str => plain(self.next_text()).map(|text| Value::Text(text.into())),
            Kind::OpenParen => {
                self.at += 1;
                let start = self.at;
                if let Some(value) = self.values(Kind::CloseParen) {
                    return Some(value);
                }
                self.at = start;
                let result = self.either()?;
                self.eat(Kind::CloseParen).then_some(Value::Truth(result))
            }
            opening @ (Kind::OpenBracket | Kind::OpenBrace) => {
                self.at += 1;
                let closing = if opening == Kind::OpenBrace { Kind::CloseBrace } else { Kind::CloseBracket };
                match self.values(closing)? {
                    Value::Text(text) => Some(Value::Several(vec![text])),
                    Value::Texts(texts) => Some(Value::Several(texts)),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// The rest of `(3, 11)` or `("win32", "cygwin")`. A single value without a comma stays one.
    fn values(&mut self, closing: Kind) -> Option<Value> {
        let (mut numbers, mut texts, mut commas) = (vec![], vec![], 0);
        while !self.eat(closing) {
            // `"win" "32"` is a single text, and nobody writes it like that.
            if numbers.len() + texts.len() > commas {
                return None;
            }
            match self.value()? {
                Value::Number(number) => numbers.push(number),
                Value::Text(text) => texts.push(text),
                _ => return None,
            }
            commas += usize::from(self.eat(Kind::Comma));
        }
        match (&numbers[..], &texts[..]) {
            (&[number], []) if commas == 0 => Some(Value::Number(number)),
            ([], [text]) if commas == 0 => Some(Value::Text(text.clone())),
            ([_, ..], []) => Some(Value::Numbers(numbers)),
            ([], [_, ..]) => Some(Value::Texts(texts)),
            _ => None,
        }
    }

    /// Something like `sys.platform`.
    fn fact(&mut self) -> Option<Value> {
        let (path, end) = self.meanings.path(self.at)?;
        self.at = end;
        self.asks = true;
        if path == "builtins.__name__" && !self.module.is_empty() {
            return Some(Value::Text(self.module.into()));
        }
        if let Some(part) = path.strip_prefix("sys.version_info") {
            return self.part_of_version(part);
        }
        if matches!(&path[..], "typing.TYPE_CHECKING" | "typing_extensions.TYPE_CHECKING") {
            return Some(Value::Truth(false));
        }
        let (name, starts) = path.strip_suffix(".startswith").map_or((&path[..], false), |name| (name, true));
        let (_, answer) = FACTS.into_iter().find(|fact| fact.0 == name)?;
        if name.ends_with("python_implementation") && !(self.eat(Kind::OpenParen) && self.eat(Kind::CloseParen)) {
            return None;
        }
        if !starts {
            return Some(Value::Text(answer.into()));
        }
        let start = if self.eat(Kind::OpenParen) { self.value()? } else { return None };
        let holds = match &start {
            Value::Text(start) => answer.starts_with(start),
            Value::Texts(all) => all.iter().any(|start| answer.starts_with(start)),
            _ => return None,
        };
        self.eat(Kind::CloseParen).then_some(Value::Truth(holds))
    }

    /// `[0]`, `[:2]`, `.major` or nothing after `sys.version_info`.
    fn part_of_version(&mut self, name: &str) -> Option<Value> {
        if let Some(at) = [".major", ".minor", ".micro"].into_iter().position(|part| part == name) {
            return Some(Value::Number(VERSION[at]));
        }
        if !name.is_empty() {
            return None;
        }
        if !self.eat(Kind::OpenBracket) {
            return Some(Value::Numbers(VERSION.into()));
        }
        let from = self.index()?;
        let part = if self.eat(Kind::Colon) {
            Value::Numbers(VERSION[..3].get(from.unwrap_or(0)..self.index()?.unwrap_or(4))?.to_vec())
        } else {
            Value::Number(*VERSION[..3].get(from?)?)
        };
        self.eat(Kind::CloseBracket).then_some(part)
    }

    /// The number at this place, if there is one.
    fn index(&mut self) -> Option<Option<usize>> {
        if self.kind()? == Kind::Int { self.next_text().parse().ok().map(Some) } else { Some(None) }
    }
}

/// What is between the quotes of a short text.
fn plain(text: &str) -> Option<&str> {
    let inner = text.get(1..text.len() - 1)?;
    (text.starts_with(['"', '\'']) && !inner.contains(['\\', '"', '\''])).then_some(inner)
}

impl Parser<'_> {
    /// The value of the test of this `if` or `elif`, if it is known before the program runs.
    fn known_test(&mut self) -> Option<bool> {
        let (source, file) = (self.source, self.file);
        // The examples in docstrings are only a part of their file.
        let lo = self.tok.lo;
        if self.in_library || self.shown.is_some() || !may_be_known(source, file, lo) {
            return None;
        }
        self.settled().tests.get(&lo).copied()
    }

    /// What is settled in this file. Without readable words there is nothing.
    pub(super) fn settled(&mut self) -> &Settled {
        let (source, file) = (self.source, self.file);
        let find = |reader: Reader| {
            let meanings = Meanings::new(source, file, &reader);
            Settled { tests: known_tests(&meanings, source, file), imports: optional_imports(&meanings) }
        };
        self.here().settled.get_or_insert_with(|| Reader::new(source, file).map(find).unwrap_or_default())
    }

    /// Reads the branch of an `if` that runs, when that is known here. `read` takes what comes
    /// after its header. Otherwise nothing happens.
    pub(super) fn settled_if(&mut self, read: &mut dyn FnMut(&mut Self) -> Result<()>) -> Result<bool> {
        let known = if self.others.contains(&self.tok.lo) { Some(false) } else { self.known_test() };
        let Some(mut test) = known else { return Ok(false) };
        let start = self.next_stmt();
        loop {
            if test {
                self.pass_header();
                read(self)?;
                break;
            }
            self.pass_branch();
            match self.tok.kind {
                Kind::Elif => match self.known_test() {
                    Some(next) => test = next,
                    None if self.class.is_some() && !self.in_function => {
                        return unsupported("this in the body of a class is", self.span());
                    }
                    None => return self.if_statement().map(|()| true),
                },
                Kind::Else => {
                    self.advance();
                    read(self)?;
                    break;
                }
                _ => break,
            }
        }
        while matches!(self.tok.kind, Kind::Elif | Kind::Else) {
            self.pass_branch();
        }
        self.at_least_pass(start);
        Ok(true)
    }

    /// A block can't be empty, so something has to stand for branches that aren't read.
    pub(super) fn at_least_pass(&mut self, start: StmtId) {
        if self.next_stmt() == start {
            let id = self.open();
            self.close(id, StmtKind::Pass);
        }
    }

    /// Goes to the `:` at the end of the header of a block.
    pub(super) fn pass_header(&mut self) {
        let has_known = std::mem::replace(&mut self.has_known, false);
        let mut depth = 0;
        while depth > 0 || !matches!(self.tok.kind, Kind::Colon | Kind::End | Kind::Error) {
            match self.tok.kind {
                Kind::OpenParen | Kind::OpenBracket | Kind::OpenBrace => depth += 1,
                Kind::CloseParen | Kind::CloseBracket | Kind::CloseBrace => depth -= 1,
                _ => {}
            }
            self.advance();
        }
        self.has_known = has_known;
        self.join_known();
    }

    /// Goes past a header and its block. Nothing in there gets a meaning.
    pub(super) fn pass_branch(&mut self) {
        let last = self.last;
        self.pass_header();
        let has_known = std::mem::replace(&mut self.has_known, false);
        self.advance();
        let end = if self.is(Kind::Newline) { Kind::Dedent } else { Kind::Newline };
        let mut level = 0;
        while !matches!(self.tok.kind, Kind::End | Kind::Error) {
            level += match self.tok.kind {
                Kind::Indent => 1,
                Kind::Dedent => -1,
                _ => 0,
            };
            if level == 0 && self.is(end) {
                break;
            }
            self.advance();
        }
        // The word after the next one is there already, and it can have a meaning again.
        self.has_known = has_known;
        self.join_known();
        self.advance();
        self.last = last;
    }

    /// Goes to the end of the block around this line.
    pub(super) fn pass_rest(&mut self) {
        let (last, has_known) = (self.last, std::mem::replace(&mut self.has_known, false));
        let mut level = 0;
        while !matches!(self.tok.kind, Kind::End | Kind::Error) {
            match self.tok.kind {
                Kind::Dedent if level == 0 => break,
                Kind::Dedent => level -= 1,
                Kind::Indent => level += 1,
                _ => {}
            }
            self.advance();
        }
        (self.last, self.has_known) = (last, has_known);
        self.join_known();
    }
}

/// The first token after a block whose `:` comes right before `at`.
pub fn after_block(words: &[Token], at: usize) -> usize {
    let end = end_of_block(words, at);
    end + usize::from(words.get(end).is_some_and(|word| word.kind == Kind::Newline))
}
