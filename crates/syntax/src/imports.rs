//! The imports of a file, for everything that needs them before the parser or beside it.

use crate::lexer::Lexer;
use crate::texts::starts_statement;
use crate::token::{Kind, Token};
use crate::{Symbols, words};
use std::ops::Range;
use typhon_base::Source;

/// `import path as name` or `from path import names`. Everything in here is a place in the tokens
/// of the file.
#[derive(Clone)]
pub struct Import {
    /// The statement around it. In `import a, b`, two imports have the same one.
    pub statement: Range<usize>,
    pub is_from: bool,
    /// How many dots stand before the path. They lead to the folders around the file.
    pub dots: usize,
    /// The names in the path.
    pub path: Vec<usize>,
    /// What it brings in. For `import a.b`, that is `a`.
    pub names: Vec<Imported>,
}

/// One name that an import brings in.
#[derive(Clone, Copy, PartialEq)]
pub struct Imported {
    /// What it is called where it comes from. This can be a `*`.
    pub original: usize,
    /// What it is called here.
    pub name: usize,
}

impl Import {
    /// The path, with this text for each token.
    pub fn module<'a>(&self, text: impl Fn(usize) -> &'a str) -> String {
        self.path.iter().map(|&at| text(at)).collect::<Vec<_>>().join(".")
    }
}

/// All imports between these tokens, also those inside of functions and other blocks.
pub fn imports(words: &[Token]) -> Vec<Import> {
    (0..words.len()).flat_map(|at| import_at(words, at)).collect()
}

/// The imports of the statement that has its `import` or `from` here.
pub fn import_at(words: &[Token], at: usize) -> Vec<Import> {
    let kind = |at: usize| words.get(at).map(|word| word.kind);
    // The only name that can stand before it is `lazy`.
    let start = if at > 0 && kind(at - 1) == Some(Kind::Name) { at - 1 } else { at };
    if !matches!(kind(at), Some(Kind::Import | Kind::From)) || !starts_statement(words, start) {
        return vec![];
    }
    let is_end = |word: &Token| matches!(word.kind, Kind::Newline | Kind::Semicolon);
    let end = words[at..].iter().position(is_end).map_or(words.len(), |end| at + end);
    let is_from = kind(at) == Some(Kind::From);
    let new = || Import { statement: start..end, is_from, dots: 0, path: vec![], names: vec![] };
    let (mut found, mut import, mut is_in_path) = (vec![], new(), true);
    for at in at + 1..end {
        match words[at].kind {
            Kind::Dot if import.path.is_empty() => import.dots += 1,
            Kind::Ellipsis => import.dots += 3,
            Kind::Import => is_in_path = false,
            Kind::Comma if !is_from => found.push(std::mem::replace(&mut import, new())),
            Kind::Star => import.names.push(Imported { original: at, name: at }),
            Kind::Name if words[at - 1].kind == Kind::As => {
                import.names.iter_mut().last().into_iter().for_each(|last| last.name = at);
            }
            Kind::Name if is_in_path => {
                if !is_from && import.path.is_empty() {
                    import.names.push(Imported { original: at, name: at });
                }
                import.path.push(at);
            }
            Kind::Name => import.names.push(Imported { original: at, name: at }),
            _ => {}
        }
    }
    found.push(import);
    found
}

/// The full names of everything in a file that could be an imported module, each with the first
/// token of its import. Those after a mistake count too, so that nobody says that they are missing.
pub fn modules(source: &Source, file: usize) -> Vec<(Token, String)> {
    let text = source.text_of(file);
    if !text.contains("import") {
        return vec![];
    }
    let words = words(source, file).unwrap_or_else(|| words_between_mistakes(source, file));
    let word = |at: usize| source.snippet(words[at].span());
    let mut found = vec![];
    for at in 0..words.len() {
        for import in import_at(&words, at) {
            let path = import.module(word);
            if !import.is_from {
                found.push((words[at], path));
                continue;
            }
            let Some(path) = source.files()[file].resolve(import.dots, &path) else { continue };
            // Each of the names can be a file, too.
            let names = import.names.iter().map(|name| word(name.original)).filter(|&name| name != "*");
            found.extend(names.map(|name| (words[at], format!("{path}.{name}"))));
            found.push((words[at], path));
        }
        let is_call =
            words[at].kind == Kind::Name && words.get(at + 1).is_some_and(|next| next.kind == Kind::OpenParen);
        if is_call && word(at) == "__import__" && words.get(at + 2).is_some_and(|name| name.kind == Kind::Str) {
            found.push((words[at], word(at + 2).trim_matches(['"', '\'']).to_string()));
        }
    }
    found
}

/// The words of a file, without those that follow a mistake in the same line.
fn words_between_mistakes(source: &Source, file: usize) -> Vec<Token> {
    let (mut symbols, mut found) = (Symbols::new(0), vec![]);
    let mut lexer = Lexer::new(source, file);
    let end = source.range(file).end;
    loop {
        let word = lexer.next(&mut symbols);
        match word.kind {
            Kind::End => return found,
            Kind::Error => {
                let rest = &source.padded()[word.lo as usize..end];
                let Some(line) = rest.find('\n') else { return found };
                lexer = Lexer::starting_at(source, file, word.lo + line as u32 + 1, vec![]);
                found.push(Token { kind: Kind::Newline, ..word });
            }
            _ => found.push(word),
        }
    }
}
