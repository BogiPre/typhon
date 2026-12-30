//! Which packages a program asks `importlib.metadata` about, and what it wants to know. The
//! compiler puts the answers into the program, so it shouldn't put in more than that.

use crate::imports::imports;
use crate::texts::{DEEPEST, Found, Reader};
use crate::token::{Kind, Token};
use typhon_base::Source;

/// The functions that need the name of a package.
const ABOUT_ONE: [&str; 5] = ["distribution", "files", "metadata", "requires", "version"];
/// Everything else that can lead to a package.
const ABOUT_ALL: [&str; 4] = ["Distribution", "distributions", "entry_points", "packages_distributions"];

/// What a program asks about packages.
#[derive(Default)]
pub struct Asked {
    /// The packages, or `None` if it can be any of them.
    pub packages: Option<Vec<String>>,
    /// The functions that it uses.
    pub functions: Vec<&'static str>,
}

impl Asked {
    fn add(&mut self, function: &'static str, package: Option<String>) {
        self.functions.push(function);
        match (&mut self.packages, package) {
            (Some(all), Some(package)) => all.push(package),
            _ => self.packages = None,
        }
    }
}

/// Finds everything in all files of the program that asks about packages.
pub fn asked(source: &Source) -> Asked {
    let mut found = Asked { packages: Some(vec![]), functions: vec![] };
    for file in (0..source.files().len()).filter(|&file| !Source::is_library(file)) {
        if source.text_of(file).contains("metadata")
            && let Some(reader) = Reader::new(source, file)
        {
            // Other modules can have such names, too. A file only asks if it imports the module.
            let names = Names::new(&reader);
            for at in 0..reader.words.len() {
                if let Some(function) = names.function(&reader, at) {
                    let package = ABOUT_ONE.contains(&function).then(|| package(source, file, &reader, at + 1));
                    found.add(function, package.flatten());
                }
            }
        }
    }
    found
}

/// The package that a call with this `(` asks about, if that is known.
fn package(source: &Source, file: usize, reader: &Reader, open: usize) -> Option<String> {
    let first =
        (reader.kind(open)? == Kind::OpenParen).then(|| reader.arguments(open)).and_then(|all| all.first().cloned())?;
    let start = first.start + if reader.kind(first.start + 1) == Some(Kind::Assign) { 2 } else { 0 };
    let module = &source.files()[file].module;
    match reader.text(start) {
        "__name__" if start + 1 == first.end => Some(module.clone()),
        "__package__" if start + 1 == first.end => Some(source.files()[file].resolve(1, "").unwrap_or_default()),
        _ => match reader.constant(start..first.end, DEEPEST) {
            Found::Code(code) => Some(code.text),
            _ => None,
        },
    }
}

/// What a file calls the module and what is in it.
#[derive(Default)]
struct Names<'a> {
    modules: Vec<&'a str>,
    functions: Vec<(&'a str, &'static str)>,
}

impl<'a> Names<'a> {
    fn new(reader: &Reader<'a>) -> Names<'a> {
        let mut names = Names::default();
        for import in imports(&reader.words) {
            let module = import.module(|at| reader.text(at));
            for name in import.names {
                let (original, known_as) = (reader.text(name.original), reader.text(name.name));
                match (import.is_from, &module[..]) {
                    (false, "importlib.metadata") if name.name == name.original => names.modules.push("metadata"),
                    (false, "importlib.metadata") => names.modules.push(known_as),
                    (true, "importlib") if original == "metadata" => names.modules.push(known_as),
                    (true, "importlib.metadata") => {
                        let function = ABOUT_ONE.iter().chain(&ABOUT_ALL).find(|&&function| function == original);
                        names.functions.extend(function.map(|&function| (known_as, function)));
                    }
                    _ => {}
                }
            }
        }
        names
    }

    /// The function that a name stands for.
    fn function(&self, reader: &Reader<'a>, at: usize) -> Option<&'static str> {
        let name = (reader.kind(at) == Some(Kind::Name)).then(|| reader.text(at))?;
        if at > 1 && reader.kind(at - 1) == Some(Kind::Dot) {
            let is_ours = self.modules.contains(&reader.text(at - 2));
            return ABOUT_ONE.into_iter().chain(ABOUT_ALL).find(|&function| is_ours && function == name);
        }
        let (_, function) = self.functions.iter().find(|(known, _)| *known == name)?;
        // An import isn't a use yet.
        let is_end = |word: &Token| {
            matches!(word.kind, Kind::Newline | Kind::Semicolon | Kind::Colon | Kind::Indent | Kind::Dedent)
        };
        let start = reader.words[..at].iter().rposition(is_end).map_or(0, |end| end + 1);
        (reader.kind(start) != Some(Kind::From)).then_some(function)
    }
}
