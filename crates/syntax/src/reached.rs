//! The parts of installed packages that a program reaches.
//!
//! A program needs a few functions of a package, not all of it. So before anything is parsed, this
//! follows names from the program's own files into the packages. What nobody mentions can go if it
//! does nothing by itself: functions, methods, classes and names for plain values. Every other
//! statement stays, every import runs its file, and so does everything that they mention.
//!
//! It only looks at words. Two things with the same name count as one, which can keep too much,
//! but never too little.

use crate::examples::header_end;
use crate::grammar;
use crate::harmless::{Class, Harmless};
use crate::imports::import_at;
use crate::meanings::Meanings;
use crate::parser::settled::{after_block, known_tests};
use crate::texts::{Reader, bindings, starts_statement};
use crate::token::Kind;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use typhon_base::{Source, Span};

/// Functions of Python that find something without its name in the program.
const FINDERS: &[&str] = &["dir", "eval", "exec", "globals", "help", "locals", "vars"];

/// The same for attributes.
const FINDING: &[&str] = &[
    "DocTestSuite",
    "Unpickler",
    "__dict__",
    "__subclasses__",
    "get_objects",
    "getattr_static",
    "getmembers",
    "getmembers_static",
    "modules",
    "run_docstring_examples",
    "testmod",
];

/// Functions that take the name of an attribute, and which of their arguments that is.
const TAKES_NAME: &[(&str, usize)] =
    &[("attrgetter", 0), ("delattr", 1), ("getattr", 1), ("hasattr", 1), ("methodcaller", 0), ("setattr", 1)];

/// What a program doesn't need of its packages.
#[derive(Default)]
pub struct Unreached {
    /// The parts that go away. In a block, something has to stand there instead.
    pub parts: Vec<(Span, bool)>,
    /// Names that a file has for certain and nobody asks it for. Imports can leave them out.
    pub names: Vec<(usize, String)>,
}

/// Where a statement stands.
#[derive(Clone, Copy, Default)]
struct Place {
    /// In a block, which can't be empty.
    in_block: bool,
    /// In a `try`, where everything can decide what comes next.
    in_try: bool,
    /// In `if TYPE_CHECKING:`, which never runs.
    is_for_types: bool,
}

/// A statement, or a method of a class.
struct Item<'a> {
    file: usize,
    words: Range<usize>,
    in_block: bool,
    /// The names that it sets.
    names: Vec<&'a str>,
    /// Whether it stays, even if nobody asks for it.
    stays: bool,
    /// The class that it is a method of.
    class: Option<usize>,
    /// If it is a class itself. Its methods come right after it.
    as_class: Option<Class<'a>>,
    is_needed: bool,
}

#[derive(Default)]
struct File<'a> {
    /// The items that set a name.
    given: HashMap<&'a str, Vec<usize>>,
    items: Range<usize>,
    /// The files that `from file import *` brings in.
    stars: Vec<usize>,
    /// The answers of tests that are known, by the place of their `if`.
    tests: HashMap<u32, bool>,
    /// The files that its imports can start.
    starts: Vec<usize>,
    is_running: bool,
    /// Whether all its names can be reached as attributes.
    is_open: bool,
    /// The first word that Python refuses. The parser says what is wrong with it.
    mistake: Option<usize>,
}

/// One name that an import brings in.
#[derive(Clone, Copy)]
struct Brought<'a> {
    /// Where it comes from, for `from file import name`.
    from: Option<usize>,
    /// What it is called there. `None` stands for `*`.
    original: Option<&'a str>,
    name: &'a str,
}

struct Search<'r, 'a> {
    source: &'a Source,
    files: Vec<File<'a>>,
    items: Vec<Item<'a>>,
    known: &'r [Option<Meanings<'r, 'a>>],
    /// The names of attributes that anything needed mentions.
    attributes: HashSet<&'a str>,
    /// The same for those that the library mentions. It can call methods of any object.
    called: HashSet<&'a str>,
    /// The methods with each name.
    methods: HashMap<&'a str, Vec<usize>>,
    /// Items that are needed, but weren't looked at.
    waiting: Vec<usize>,
    asked: HashSet<(usize, &'a str)>,
    /// Whether something can be found without its name. Then everything has to stay.
    finds: bool,
}

/// Finds what the program doesn't need of its installed files. Files that can't be read stay whole,
/// so that the parser can say why.
pub fn unreached(source: &Source) -> Unreached {
    let count = source.files().len();
    if !source.files().iter().any(|file| file.is_installed) {
        return Unreached::default();
    }
    let readers: Vec<_> =
        (0..count).map(|file| (!Source::is_library(file)).then(|| Reader::new(source, file)).flatten()).collect();
    let known: Vec<_> = (0..count).map(|file| Some(Meanings::new(source, file, readers[file].as_ref()?))).collect();
    let library = (0..count).filter(|&file| Source::is_library(file)).map(|file| source.text_of(file));
    let mut search = Search {
        source,
        files: (0..count).map(|_| File::default()).collect(),
        items: vec![],
        known: &known,
        attributes: HashSet::new(),
        called: library.flat_map(attributes).collect(),
        methods: HashMap::new(),
        waiting: vec![],
        asked: HashSet::new(),
        finds: false,
    };
    for file in 0..count {
        search.read(file);
    }
    // Everything in the program's own files counts.
    for file in 0..count {
        if !source.files()[file].is_installed {
            search.run(file);
        }
    }
    while !search.finds
        && let Some(item) = search.waiting.pop()
    {
        search.look_at(item);
    }
    search.rest()
}

/// The names after each `.` in a text.
fn attributes(text: &str) -> impl Iterator<Item = &str> {
    text.split('.').skip(1).filter_map(|rest| {
        let end = rest.find(|c: char| c != '_' && !c.is_alphanumeric()).unwrap_or(rest.len());
        (end > 0).then(|| &rest[..end])
    })
}

impl<'a> Search<'_, 'a> {
    fn read(&mut self, file: usize) {
        let start = self.items.len();
        if let Some(known) = &self.known[file] {
            let all = 0..known.reader.words.len();
            self.files[file].tests = known_tests(known, self.source, file);
            if self.source.files()[file].is_installed {
                self.files[file].mistake = grammar::mistake(self.source, &known.reader.words);
            }
            self.files[file].starts = self.started(file, all.clone());
            if self.source.files()[file].is_installed {
                self.block(file, all, Place::default());
            } else if !all.is_empty() {
                // An own file is one statement that does everything.
                self.add(Item { stays: true, ..Item::new(file, all) });
            }
        }
        self.files[file].items = start..self.items.len();
    }

    /// What the names in a file mean. Only files with readable words have items.
    fn known(&self, file: usize) -> &Meanings<'_, 'a> {
        self.known[file].as_ref().expect("its words were read")
    }

    fn kind(&self, file: usize, at: usize) -> Option<Kind> {
        self.known(file).reader.kind(at)
    }

    fn text(&self, file: usize, at: usize) -> &'a str {
        self.known(file).reader.text(at)
    }

    /// The first token after the block of the header that starts here.
    fn after(&self, file: usize, at: usize) -> usize {
        let words = &self.known(file).reader.words;
        after_block(words, header_end(words, at))
    }

    /// The end of the line, or of the part of it before a `;`.
    fn statement_end(&self, file: usize, start: usize, ends: &[Kind]) -> usize {
        let words = &self.known(file).reader.words;
        words[start..].iter().position(|word| ends.contains(&word.kind)).map_or(words.len(), |at| start + at)
    }

    /// Adds the statements between these tokens.
    fn block(&mut self, file: usize, all: Range<usize>, place: Place) {
        let mut at = all.start;
        while at < all.end {
            let start = at;
            if matches!(self.kind(file, at), Some(Kind::Newline | Kind::Indent | Kind::Dedent | Kind::Semicolon)) {
                at += 1;
                continue;
            }
            while self.kind(file, at) == Some(Kind::At) {
                at = self.statement_end(file, at, &[Kind::Newline]) + 1;
            }
            match self.kind(file, at) {
                Some(Kind::If | Kind::Try) => {
                    at = self.branches(file, at, place);
                    continue;
                }
                Some(Kind::Def | Kind::Class | Kind::Async | Kind::For | Kind::While | Kind::With) => {
                    at = self.after(file, at);
                    // The `else` of a loop belongs to it.
                    while self.kind(file, at) == Some(Kind::Else) {
                        at = self.after(file, at);
                    }
                }
                _ => {
                    at = self.statement_end(file, at, &[Kind::Newline, Kind::Semicolon]);
                    // `match value:`
                    if self.kind(file, at) == Some(Kind::Newline) && self.kind(file, at + 1) == Some(Kind::Indent) {
                        at = self.after(file, start);
                    }
                }
            }
            self.statement(file, start..at.min(all.end), place);
        }
    }

    /// Adds the statements in the branches of an `if` or a `try` that can run. Returns what comes
    /// after all of them.
    fn branches(&mut self, file: usize, start: usize, place: Place) -> usize {
        let mut at = start;
        let mut is_settled = false;
        let mut in_try = place.in_try;
        loop {
            let words = &self.known(file).reader.words;
            let (kind, body, after) = (words[at].kind, header_end(words, at), self.after(file, at));
            let known = self.files[file].tests.get(&words[at].lo).copied();
            in_try |= kind == Kind::Try;
            // Types can come from the branch for them, even if it never runs.
            let is_for_types = known == Some(false) && (at + 1..body).any(|at| self.text(file, at) == "TYPE_CHECKING");
            if !is_settled && (known != Some(false) || is_for_types) {
                if body > at + 2 {
                    // Whatever is in the branch, the test for it stays.
                    self.add(Item { stays: true, ..Item::new(file, at + 1..body - 1) });
                }
                let is_for_types = place.is_for_types || is_for_types;
                self.block(file, body..after, Place { in_block: true, in_try, is_for_types });
            }
            is_settled |= known == Some(true);
            at = after;
            if !matches!(self.kind(file, at), Some(Kind::Elif | Kind::Else | Kind::Except | Kind::Finally)) {
                return at;
            }
        }
    }

    fn add(&mut self, item: Item<'a>) {
        let number = self.items.len();
        for &name in &item.names {
            let place = match item.class {
                Some(_) => self.methods.entry(name),
                None => self.files[item.file].given.entry(name),
            };
            place.or_default().push(number);
        }
        self.items.push(item);
    }

    /// Adds a statement that isn't an `if` or a `try`.
    fn statement(&mut self, file: usize, words: Range<usize>, place: Place) {
        let known = self.known[file].as_ref().expect("its words were read");
        let harmless = Harmless { known };
        let start = self.after_decorators(file, words.start);
        let set = bindings(&known.reader.words, words.clone());
        let mut names: Vec<&str> = set.iter().map(|set| self.text(file, set.name)).collect();
        let mut as_class = None;
        let can_go = match (self.kind(file, start), self.kind(file, start + 1)) {
            (Some(Kind::Def), _) => harmless.function(words.start, start),
            (Some(Kind::Async), Some(Kind::Def)) => harmless.function(words.start, start + 1),
            (Some(Kind::Class), _) => {
                as_class = Some(harmless.class(words.start, start));
                // Whether it can go is only clear when its bases are known.
                true
            }
            (Some(Kind::Name), Some(Kind::Colon)) if names.is_empty() => {
                names.push(self.text(file, start));
                harmless.assignment(words.clone())
            }
            _ => harmless.assignment(words.clone()),
        };
        // Nothing in there ever runs.
        let can_go = can_go || place.is_for_types && !names.is_empty();
        let mut item = Item {
            in_block: place.in_block,
            names,
            stays: !can_go || place.in_try || !self.has_room(file, &words, place.in_block),
            ..Item::new(file, words)
        };
        let methods = as_class.as_ref().map_or(vec![], |class| class.methods.clone());
        item.as_class = as_class;
        let class = self.items.len();
        self.add(item);
        for method in methods {
            let stays = !method.can_go || !self.has_room(file, &method.words, true);
            let names = vec![method.name];
            self.add(Item { class: Some(class), names, in_block: true, stays, ..Item::new(file, method.words) });
        }
    }

    /// Whether a statement has its lines for itself, so that something else can stand there.
    fn has_room(&self, file: usize, words: &Range<usize>, in_block: bool) -> bool {
        const PASS: usize = 4;
        let span = self.span(file, words);
        let text = self.source.padded();
        let before = text[..span.lo as usize].rsplit('\n').next().unwrap_or_default();
        let after = text[span.hi as usize..].lines().next().unwrap_or_default().trim_start();
        let first = self.source.snippet(span).lines().next().unwrap_or_default();
        before.trim().is_empty() && (after.is_empty() || after.starts_with('#')) && (!in_block || first.len() >= PASS)
    }

    /// Where a statement is, without the end of its last line.
    fn span(&self, file: usize, words: &Range<usize>) -> Span {
        let all = &self.known(file).reader.words;
        let is_end = |at: &usize| matches!(all[*at].kind, Kind::Newline | Kind::Indent | Kind::Dedent);
        let last = words.clone().rev().find(|at| !is_end(at)).unwrap_or(words.start);
        Span::new(all[words.start].lo, all[last].hi)
    }

    /// The files that an import runs, and the names that it brings in.
    fn import(&self, file: usize, at: usize) -> (Vec<usize>, Vec<Brought<'a>>) {
        let (mut runs, mut names) = (vec![], vec![]);
        let words = &self.known(file).reader.words;
        for import in import_at(words, at) {
            let path = import.module(|at| self.text(file, at));
            let dots = if import.is_from { import.dots } else { 0 };
            // The parser says what is wrong with other ones.
            let Some(module) = self.source.files()[file].resolve(dots, &path) else { continue };
            self.runs(&mut runs, &module);
            let from = self.source.module(&module).filter(|_| import.is_from);
            for name in &import.names {
                let original = (words[name.original].kind != Kind::Star).then(|| self.text(file, name.original));
                names.push(Brought { from, original, name: self.text(file, name.name) });
                if let Some(original) = original.filter(|_| import.is_from) {
                    runs.extend(self.source.module(&format!("{module}.{original}")));
                }
            }
        }
        (runs, names)
    }

    /// Notes the files that run for a module: its own, and those of the packages around it.
    fn runs(&self, all: &mut Vec<usize>, module: &str) {
        let ends = module.match_indices('.').map(|(at, _)| at).chain([module.len()]);
        all.extend(ends.filter_map(|end| self.source.module(&module[..end])));
    }

    /// The files that a file can start. The packages around it have started before.
    fn started(&self, file: usize, words: Range<usize>) -> Vec<usize> {
        let module = &self.source.files()[file].module;
        let is_around = |other: usize| {
            let other = &self.source.files()[other].module;
            module.strip_prefix(&other[..]).is_some_and(|rest| rest.starts_with('.'))
        };
        let mut all: Vec<usize> = words.flat_map(|at| self.import(file, at).0).collect();
        all.retain(|&other| !Source::is_library(other) && !is_around(other));
        all.sort_unstable();
        all.dedup();
        all
    }

    /// Whether a file can still be running when another one asks it for something.
    fn is_around(&self, file: usize, other: usize) -> bool {
        let (mut seen, mut waiting) = (HashSet::from([file]), vec![file]);
        while let Some(next) = waiting.pop() {
            if next == other {
                return true;
            }
            waiting.extend(self.files[next].starts.iter().filter(|&&next| seen.insert(next)));
        }
        false
    }

    /// Whether a file certainly has a name, for one that imports it.
    fn has(&self, file: usize, name: &str, other: usize) -> bool {
        self.known[file].as_ref().is_some_and(|known| known.has(name, usize::MAX)) && !self.is_around(file, other)
    }

    /// A file runs, and with it everything that does more than define names.
    fn run(&mut self, file: usize) {
        if Source::is_library(file) || std::mem::replace(&mut self.files[file].is_running, true) {
            return;
        }
        for item in self.files[file].items.clone() {
            if self.items[item].class.is_none() && (self.items[item].stays || !self.is_calm(item)) {
                self.need(item);
            }
        }
    }

    /// Whether making a class does nothing. Other statements say that themselves.
    fn is_calm(&self, item: usize) -> bool {
        const DEEPEST: u32 = 32;
        self.items[item].as_class.is_none() || self.makes_nothing(item, DEEPEST)
    }

    fn makes_nothing(&self, item: usize, left: u32) -> bool {
        let file = self.items[item].file;
        let Some(class) = &self.items[item].as_class else { return false };
        class.can_go
            && match (class.bases.as_deref(), left.checked_sub(1)) {
                (Some([]), _) => true,
                (Some(&[base]), Some(left)) => {
                    let harmless = Harmless { known: self.known(file) };
                    let own = self.class_at(file, base).filter(|_| harmless.is_plain_base(base));
                    harmless.is_calm_base(base)
                        || own.is_some_and(|base| {
                            let is_quiet = |class: &Class| !class.has_hook;
                            self.items[base].as_class.as_ref().is_some_and(is_quiet) && self.makes_nothing(base, left)
                        })
                }
                _ => false,
            }
    }

    /// Whether something else than the package's own code can call the methods of a class, or look
    /// through them.
    fn is_called_from_outside(&self, item: usize, left: u32) -> bool {
        let file = self.items[item].file;
        let bases = self.items[item].as_class.as_ref().and_then(|class| class.bases.as_ref());
        let (Some(bases), Some(left)) = (bases, left.checked_sub(1)) else { return true };
        bases.iter().any(|&base| {
            !Harmless { known: self.known(file) }.is_silent_base(base)
                && self.class_at(file, base).is_none_or(|base| self.is_called_from_outside(base, left))
        })
    }

    /// The class of a package that a name like `module.Class` certainly stands for, seen from the
    /// place where it is a base.
    fn class_at(&self, file: usize, at: usize) -> Option<usize> {
        let mut end = at + 1;
        let is_before = |&item: &usize| self.items[item].words.end <= at;
        let mut found = self.made(file, self.text(file, at), 16).filter(|made| match made {
            Made::Item(item) => self.items[*item].file != file || is_before(item),
            Made::Module(_) => true,
        })?;
        while self.kind(file, end) == Some(Kind::Dot) {
            let Made::Module(module) = found else { return None };
            found = self.made(module, self.text(file, end + 1), 16)?;
            end += 2;
        }
        let Made::Item(item) = found else { return None };
        self.items[item].as_class.is_some().then_some(item)
    }

    /// The only thing that a name of a file can stand for, even if it comes from another file.
    fn made(&self, file: usize, name: &str, left: u32) -> Option<Made> {
        let [item] = self.files[file].given.get(name)?[..] else { return None };
        if self.known(file).set(name).len() != 1 || !self.known(file).has(name, usize::MAX) {
            return None;
        }
        let Some(start) = self.import_in(item) else { return Some(Made::Item(item)) };
        let (_, names) = self.import(file, start);
        let brought = names.iter().find(|brought| brought.name == name)?;
        let Some(from) = brought.from else {
            // `import package.module` only makes a name for the package.
            let module = import_at(&self.known(file).reader.words, start)
                .into_iter()
                .find(|import| import.names.iter().any(|imported| self.text(file, imported.name) == name))?;
            let is_renamed = module.names[0].name != module.names[0].original;
            let path = if is_renamed { module.module(|at| self.text(file, at)) } else { name.to_string() };
            return self.source.module(&path).filter(|&file| !Source::is_library(file)).map(Made::Module);
        };
        let (original, left) = (brought.original?, left.checked_sub(1)?);
        if self.known[from].is_none() || self.is_around(from, file) {
            return None;
        }
        self.made(from, original, left).or_else(|| {
            let inner = format!("{}.{original}", self.source.files()[from].module);
            let is_free = !self.files[from].given.contains_key(original);
            self.source.module(&inner).filter(|_| is_free).map(Made::Module)
        })
    }

    /// Where the `import` or `from` is, if a statement is one. `lazy` can stand before it.
    fn import_in(&self, item: usize) -> Option<usize> {
        let (file, start) = (self.items[item].file, self.items[item].words.start);
        (start..start + 2).find(|&at| !import_at(&self.known(file).reader.words, at).is_empty())
    }

    fn need(&mut self, item: usize) {
        if !std::mem::replace(&mut self.items[item].is_needed, true) {
            self.waiting.push(item);
        }
    }

    /// Somebody needs what a file has under this name.
    fn ask(&mut self, file: usize, name: &'a str) {
        if Source::is_library(file) || !self.asked.insert((file, name)) {
            return;
        }
        if let Some(items) = self.files[file].given.get(name) {
            for item in items.clone() {
                self.need(item);
                if let Some(at) = self.import_in(item) {
                    self.follow(file, at, |brought| brought.name == name);
                }
            }
        }
        self.files[file].stars.clone().into_iter().for_each(|other| self.ask(other, name));
        if let Some(inner) = self.source.module(&format!("{}.{name}", self.source.files()[file].module)) {
            self.open(inner);
        } else if !self.files[file].given.contains_key(name) && !name.starts_with("__") {
            // `def __getattr__(name)` in a file gives what isn't there.
            self.ask(file, "__getattr__");
        }
    }

    /// Somebody has a file as a module, so each of its names can be an attribute.
    fn open(&mut self, file: usize) {
        self.run(file);
        if Source::is_library(file) || std::mem::replace(&mut self.files[file].is_open, true) {
            return;
        }
        self.attributes.clone().into_iter().for_each(|name| self.ask_open(file, name));
    }

    /// Looks for an attribute in a module. Most of them belong to something else.
    fn ask_open(&mut self, file: usize, name: &'a str) {
        let inner = format!("{}.{name}", self.source.files()[file].module);
        let is_there = self.files[file].given.contains_key(name) || self.source.module(&inner).is_some();
        let gives_any = !self.files[file].stars.is_empty() || self.files[file].given.contains_key("__getattr__");
        if is_there || gives_any {
            self.ask(file, name);
        }
    }

    fn mention_attribute(&mut self, name: &'a str) {
        if !self.attributes.insert(name) {
            return;
        }
        for file in 0..self.files.len() {
            if self.files[file].is_open {
                self.ask_open(file, name);
            }
        }
        for method in self.methods.get(name).cloned().unwrap_or_default() {
            if self.items[method].class.is_some_and(|class| self.items[class].is_needed) {
                self.need(method);
            }
        }
    }

    /// Follows everything that a needed item mentions.
    fn look_at(&mut self, item: usize) {
        const DEEPEST: u32 = 32;
        let (file, words) = (self.items[item].file, self.items[item].words.clone());
        let is_own = !self.source.files()[file].is_installed;
        if let Some(at) = self.import_in(item).filter(|_| !is_own) {
            return self.follow_partly(file, at);
        }
        let mut inside: Vec<Range<usize>> = vec![];
        if let Some(class) = &self.items[item].as_class {
            inside = class.methods.iter().map(|method| method.words.clone()).collect();
            let takes_all = self.is_called_from_outside(item, DEEPEST);
            for method in item + 1..=item + inside.len() {
                let name = self.items[method].names[0];
                let is_mentioned = self.attributes.contains(name) || self.called.contains(name);
                if takes_all || is_mentioned || self.items[method].stays {
                    self.need(method);
                }
            }
        }
        // Names in a class can stand for its methods, also in the header of one.
        let header = match (self.items[item].class, &self.items[item].as_class) {
            (Some(_), _) => header_end(&self.known(file).reader.words, self.after_decorators(file, words.start)),
            (_, Some(_)) => words.end,
            _ => words.start,
        };
        let is_list = self.kind(file, words.start) == Some(Kind::Name) && self.text(file, words.start) == "__all__";
        let mut at = words.start;
        while at < words.end && !self.finds {
            let word = self.known(file).reader.words[at];
            if let Some(end) = inside.iter().find(|part| part.start == at).map(|part| part.end) {
                at = end;
                continue;
            }
            let starts = at == words.start || starts_statement(&self.known(file).reader.words, at);
            match word.kind {
                Kind::Import | Kind::From if starts => {
                    self.follow(file, at, |_| true);
                    at = self.statement_end(file, at, &[Kind::Newline, Kind::Semicolon]);
                    continue;
                }
                Kind::If | Kind::Elif if starts => match self.files[file].tests.get(&word.lo) {
                    Some(true) => {
                        let start = self.after(file, at);
                        let mut end = start;
                        while matches!(self.kind(file, end), Some(Kind::Elif | Kind::Else)) {
                            end = self.after(file, end);
                        }
                        // Without an `else`, there is nothing to leave out.
                        inside.extend((end > start).then_some(start..end));
                    }
                    Some(false) => {
                        at = self.after(file, at);
                        continue;
                    }
                    None => {}
                },
                Kind::Name => {
                    let name = self.text(file, at);
                    self.finds |= self.finds_others(file, at);
                    let is_part = at > words.start && self.kind(file, at - 1) == Some(Kind::Dot);
                    if !is_part {
                        self.ask(file, name);
                    }
                    // A class of the program can have a method of a protocol in a package.
                    let is_def = at > words.start && self.kind(file, at - 1) == Some(Kind::Def);
                    let is_argument = self.kind(file, at + 1) == Some(Kind::Assign);
                    if is_part || is_own || is_def || is_argument || at < header {
                        self.mention_attribute(name);
                    }
                }
                // A text by itself is only a remark. Others can be names or types.
                Kind::Str if !is_list && !(starts && self.kind(file, at + 1) == Some(Kind::Newline)) => {
                    let text = self.source.snippet(word.span());
                    if at > 1 && matches!(self.text(file, at - 2), "import_module" | "__import__") {
                        let module = self.source.module(text.trim_matches(['"', '\'']));
                        module.into_iter().for_each(|module| self.open(module));
                    }
                    for part in text.split(|c: char| !(c == '_' || c.is_alphanumeric())) {
                        if part.starts_with(|c: char| c == '_' || c.is_alphabetic()) {
                            self.ask(file, part);
                            self.mention_attribute(part);
                        }
                    }
                }
                _ => {}
            }
            at += 1;
        }
    }

    fn after_decorators(&self, file: usize, mut at: usize) -> usize {
        while self.kind(file, at) == Some(Kind::At) {
            at = self.statement_end(file, at, &[Kind::Newline]) + 1;
        }
        at
    }

    /// Whether a name stands for a way to find other things without their names, such as
    /// `getattr(object, "get_" + name)`.
    fn finds_others(&self, file: usize, at: usize) -> bool {
        let (known, name) = (self.known(file), self.text(file, at));
        let takes = TAKES_NAME.iter().find(|(takes, _)| *takes == name);
        if takes.is_none() && !FINDERS.contains(&name) && !FINDING.contains(&name) {
            return false;
        }
        let is_part = at > 0 && self.kind(file, at - 1) == Some(Kind::Dot);
        if is_part {
            // Many things have modules, but only those of `sys` are all of them.
            let is_other = name == "modules" && self.text(file, at - 2) != "sys" && known.of(at - 2).is_none();
            if FINDERS.contains(&name) || is_other {
                return false;
            }
        } else {
            let is_own = known.owners.owner_code(at).is_some() || known.has(name, usize::MAX);
            if !known.owners.is_variable(at) || is_own && known.of(at).is_none() {
                return false;
            }
        }
        let Some(&(_, place)) = takes else { return true };
        if self.kind(file, at + 1) != Some(Kind::OpenParen) {
            // Somebody passes the function on.
            return true;
        }
        let is_text = |words: &Range<usize>| words.len() == 1 && self.kind(file, words.start) == Some(Kind::Str);
        !known.reader.arguments(at + 1).get(place).is_some_and(is_text)
    }

    /// Runs what an import runs, and asks for some of its names.
    fn follow(&mut self, file: usize, at: usize, is_meant: impl Fn(&Brought) -> bool) {
        let (runs, names) = self.import(file, at);
        for &other in &runs {
            self.run(other);
        }
        for brought in names.iter().filter(|brought| is_meant(brought)) {
            match (brought.from, brought.original) {
                (None, _) => runs.iter().for_each(|&other| self.open(other)),
                (Some(from), Some(name)) => {
                    self.ask(from, name);
                    let inner = self.source.module(&format!("{}.{name}", self.source.files()[from].module));
                    inner.into_iter().for_each(|inner| self.open(inner));
                }
                (Some(from), None) => self.take_all(file, from),
            }
        }
    }

    /// Follows an import that stays, although nobody may need all of its names.
    fn follow_partly(&mut self, file: usize, at: usize) {
        let (_, names) = self.import(file, at);
        let is_uncertain = |brought: &Brought| match (brought.from, brought.original) {
            (Some(from), Some(name)) => !self.has(from, name, file),
            (Some(_), None) => true,
            (None, _) => false,
        };
        let uncertain: HashSet<&str> = names.iter().filter(|name| is_uncertain(name)).map(|name| name.name).collect();
        self.follow(file, at, |brought| uncertain.contains(brought.name));
    }

    /// `from file import *`
    fn take_all(&mut self, file: usize, from: usize) {
        if self.files[file].stars.contains(&from) {
            return;
        }
        self.files[file].stars.push(from);
        self.ask(from, "__all__");
        // Python wants everything in `__all__`, whether somebody uses it or not.
        for item in self.files[from].given.get("__all__").cloned().unwrap_or_default() {
            for at in self.items[item].words.clone() {
                let name = self.text(from, at).trim_matches(['"', '\'']);
                if self.kind(from, at) == Some(Kind::Str) && !self.has(from, name, file) {
                    self.ask(from, name);
                }
            }
        }
        // What was asked for before can be in there.
        let asked: Vec<&str> = self.asked.iter().filter(|asked| asked.0 == file).map(|asked| asked.1).collect();
        asked.into_iter().for_each(|name| self.ask(from, name));
        if self.files[file].is_open {
            self.attributes.clone().into_iter().for_each(|name| self.ask_open(file, name));
        }
    }

    /// Everything that nobody needed.
    fn rest(self) -> Unreached {
        let mut found = Unreached::default();
        if self.finds {
            return found;
        }
        for item in &self.items {
            let is_method_of_nothing = item.class.is_some_and(|class| !self.items[class].is_needed);
            // Nobody reads a file that nothing imports.
            let file = &self.files[item.file];
            let is_wrong = file.mistake.is_some_and(|at| (item.words.start..=item.words.end).contains(&at));
            if !item.is_needed && !is_method_of_nothing && file.is_running && !is_wrong {
                found.parts.push((self.span(item.file, &item.words), item.in_block));
            }
        }
        for (file, known) in self.files.iter().enumerate().filter(|(file, _)| self.source.files()[*file].is_installed) {
            let is_free =
                |name: &&&str| !self.asked.contains(&(file, **name)) && self.known(file).has(name, usize::MAX);
            found.names.extend(known.given.keys().filter(is_free).map(|name| (file, name.to_string())));
        }
        found
    }
}

/// What a name of a package stands for.
enum Made {
    Item(usize),
    Module(usize),
}

impl Item<'_> {
    fn new(file: usize, words: Range<usize>) -> Self {
        Item {
            file,
            words,
            in_block: false,
            names: vec![],
            stays: false,
            class: None,
            as_class: None,
            is_needed: false,
        }
    }
}
