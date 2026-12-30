//! What the names in a file stand for, where that is certain before the parser has read it.

use crate::examples::{header_end, next_line};
use crate::imports::{Import, imports};
use crate::texts::{Binding, Reader, bindings, end_of_block};
use crate::token::Kind;
use crate::variables::Owners;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use typhon_base::Source;

pub struct Meanings<'r, 'a> {
    source: &'a Source,
    pub reader: &'r Reader<'a>,
    pub owners: Owners<'r, 'a>,
    imports: Vec<Import>,
    /// Every place that sets a name of the module.
    set: HashMap<&'a str, Vec<usize>>,
    /// Those that are certainly done once the file has come past them.
    certain: HashSet<usize>,
    /// The names that the module deletes again.
    deleted: HashSet<&'a str>,
    /// The names after `global` and `nonlocal`, which other code can set.
    said: HashSet<&'a str>,
    /// The bodies of the classes, and the names that are set there.
    classes: Vec<(Range<usize>, HashSet<&'a str>)>,
    /// The names that `import *` can bring in from files that aren't Python's own.
    brought: HashSet<&'a str>,
}

impl<'r, 'a> Meanings<'r, 'a> {
    pub fn new(source: &'a Source, file: usize, reader: &'r Reader<'a>) -> Self {
        let words = &reader.words;
        let (mut set, mut certain): (HashMap<&str, Vec<usize>>, _) = (HashMap::new(), HashSet::new());
        let mut deleted = HashSet::new();
        let (mut level, mut first, mut done) = (0, None, 0);
        for Binding { name, .. } in bindings(words, 0..words.len()) {
            for at in done..name.max(done) {
                level += (words[at].kind == Kind::Indent) as i32 - (words[at].kind == Kind::Dedent) as i32;
                let is_edge = matches!(words[at].kind, Kind::Indent | Kind::Dedent | Kind::Newline);
                first = if is_edge { None } else { first.or(Some(words[at].kind)) };
            }
            done = done.max(name);
            set.entry(reader.text(name)).or_default().push(name);
            match first.unwrap_or(words[name].kind) {
                Kind::Del => _ = deleted.insert(reader.text(name)),
                Kind::For | Kind::While | Kind::With | Kind::If | Kind::Elif | Kind::Else => {}
                Kind::Try | Kind::Except | Kind::Finally => {}
                Kind::Async if reader.kind(name - 1) != Some(Kind::Def) => {}
                _ if level > 0 || reader.kind(name + 1) == Some(Kind::Walrus) => {}
                _ => _ = certain.insert(name),
            }
        }
        let is_said = |at: &usize| matches!(words[*at].kind, Kind::Global | Kind::Nonlocal);
        let said = (0..words.len()).filter(is_said).flat_map(|at| at + 1..next_line(words, at));
        let class = |at: usize| {
            let start = header_end(words, at);
            let body = start..end_of_block(words, start);
            let names = bindings(words, body.clone()).into_iter().map(|binding| reader.text(binding.name));
            (body, names.collect())
        };
        let imports = imports(words);
        let (mut brought, mut seen) = (HashSet::new(), vec![file]);
        bring(source, file, reader, &imports, &mut seen, &mut brought);
        Meanings {
            source,
            reader,
            owners: Owners::new(reader),
            imports,
            set,
            certain,
            deleted,
            said: said.map(|at| reader.text(at)).collect(),
            classes: (0..words.len()).filter(|&at| words[at].kind == Kind::Class).map(class).collect(),
            brought,
        }
    }

    /// The full name of what a name stands for, such as `sys`, `typing.TYPE_CHECKING` or
    /// `builtins.len`, if that is something of Python itself. Only a single import can set the
    /// name, and it has to be one that has certainly run by then.
    pub fn of(&self, at: usize) -> Option<String> {
        let name = self.reader.text(at);
        let is_in_class = || self.classes.iter().any(|(body, names)| body.contains(&at) && names.contains(name));
        let is_unclear = || self.brought.contains(name) || self.said.contains(name) || is_in_class();
        if self.reader.kind(at) != Some(Kind::Name) || is_unclear() {
            return None;
        }
        let set = match self.owners.owner_code(at) {
            Some(code) => {
                let all = bindings(&self.reader.words, code).into_iter().map(|binding| binding.name);
                let all: Vec<usize> = all.filter(|&set| self.reader.text(set) == name).collect();
                // A parameter has no such place.
                (!all.is_empty()).then_some(all)?
            }
            None => self.set.get(name).cloned().unwrap_or_default(),
        };
        let set = match set[..] {
            [] => return Some(format!("builtins.{name}")),
            [set] => set,
            _ => return None,
        };
        let import = self.imports.iter().find(|import| import.names.iter().any(|name| name.name == set))?;
        let imported = import.names.iter().find(|name| name.name == set)?;
        let mut module = import.module(|at| self.reader.text(at));
        let own = self.source.module(&module).filter(|&file| !Source::is_library(file));
        // This package only brings what this version of Python has itself.
        if module == "typing_extensions" && own.is_none_or(|file| self.source.is_replaced(file)) {
            let is_warning = self.reader.text(imported.original) == "deprecated";
            module = if is_warning { "warnings" } else { "typing" }.into();
        } else if own.is_some() {
            return None;
        }
        if import.dots > 0 || !self.has_run(import, at) {
            return None;
        }
        Some(match import.is_from {
            true => format!("{module}.{}", self.reader.text(imported.original)),
            // `import os.path` only makes a name for `os`.
            false if imported.name == imported.original => name.to_string(),
            false => module,
        })
    }

    /// The same for `name.part.part`, and the place after it.
    pub fn path(&self, at: usize) -> Option<(String, usize)> {
        let (mut path, mut end) = (self.of(at)?, at + 1);
        while self.reader.kind(end) == Some(Kind::Dot) && self.reader.kind(end + 1) == Some(Kind::Name) {
            path = format!("{path}.{}", self.reader.text(end + 1));
            end += 2;
        }
        Some((path, end))
    }

    /// The places that set a name of the module, if nothing else can set it.
    pub fn set(&self, name: &str) -> &[usize] {
        let is_unclear = self.brought.contains(name) || self.said.contains(name);
        if is_unclear { &[] } else { self.set.get(name).map_or(&[], |all| all) }
    }

    /// Whether the module certainly has a value for a name before this place. The end of the file
    /// is `usize::MAX`.
    pub fn has(&self, name: &str, before: usize) -> bool {
        let is_set = |all: &Vec<usize>| all.iter().any(|&at| at < before && self.certain.contains(&at));
        !self.said.contains(name) && !self.deleted.contains(name) && self.set.get(name).is_some_and(is_set)
    }

    /// Whether an import comes before a place, in a block around it.
    fn has_run(&self, import: &Import, at: usize) -> bool {
        let words = &self.reader.words;
        let line = words[..import.statement.start].iter().rposition(|word| word.kind == Kind::Newline);
        let mut line = words[line.map_or(0, |end| end + 1)..import.statement.start].iter();
        // What stands behind the `:` of a header only runs with it.
        let is_apart = line.all(|word| word.kind != Kind::Colon);
        let mut level = 0;
        let mut levels = words.get(import.statement.end..at).unwrap_or_default().iter().map(|word| {
            level += (word.kind == Kind::Indent) as i32 - (word.kind == Kind::Dedent) as i32;
            level
        });
        import.statement.end <= at && is_apart && levels.all(|level| level >= 0)
    }
}

/// Adds the names that a file gets from others with `import *`. What isn't there brings nothing.
fn bring<'a>(
    source: &'a Source,
    file: usize,
    reader: &Reader<'a>,
    imports: &[Import],
    seen: &mut Vec<usize>,
    brought: &mut HashSet<&'a str>,
) {
    let has_star = |import: &&Import| import.names.iter().any(|name| reader.kind(name.original) == Some(Kind::Star));
    for import in imports.iter().filter(has_star) {
        let path = import.module(|at| reader.text(at));
        let Some(module) = source.files()[file].resolve(import.dots, &path) else { continue };
        let Some(other) = source.module(&module).filter(|other| !Source::is_library(*other)) else { continue };
        if seen.contains(&other) {
            continue;
        }
        seen.push(other);
        // The modules in a package are names of it too.
        let parts = source.files().iter().filter_map(|file| file.module.strip_prefix(&*module)?.strip_prefix('.'));
        brought.extend(parts.filter(|part| !part.contains('.')));
        let Some(reader) = Reader::new(source, other) else { continue };
        let all = bindings(&reader.words, 0..reader.words.len());
        brought.extend(all.iter().map(|binding| reader.text(binding.name)));
        bring(source, other, &reader, &self::imports(&reader.words), seen, brought);
    }
}
