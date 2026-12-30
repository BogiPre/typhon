//! What Python needs of the text of a module that is compiled: how it starts, and the classes that
//! Python makes from the same text.

use typhon_base::{Source, Span};
use typhon_syntax::{Kind, Token};

/// The statements outside of everything else, each with all that is in it.
fn statements(source: &Source, file: usize) -> Vec<Vec<Token>> {
    let mut all: Vec<Vec<Token>> = vec![vec![]];
    let mut depth = 0;
    for word in typhon_syntax::words(source, file).expect("the parser has read it") {
        let last = all.last_mut().expect("there is always one");
        match word.kind {
            Kind::Indent => depth += 1,
            Kind::Dedent => {
                depth -= 1;
                if depth == 0 {
                    all.push(vec![]);
                }
            }
            // A block can follow, or not.
            Kind::Newline | Kind::Semicolon if depth == 0 => {
                if !last.last().is_some_and(|last| last.kind == Kind::Colon) {
                    all.push(vec![]);
                }
            }
            Kind::Newline => {}
            _ => last.push(word),
        }
    }
    all.retain(|words| !words.is_empty());
    all
}

fn span_of(words: &[Token]) -> Span {
    Span::new(words[0].lo, words[words.len() - 1].hi)
}

/// The text of a class with the decorators above it. `at` is where its name is. There is none if it
/// is inside of something else.
pub fn of_class(source: &Source, file: usize, at: u32) -> Option<Span> {
    let mut above = None;
    for words in statements(source, file) {
        match words[0].kind {
            Kind::At => _ = above.get_or_insert(words[0].lo),
            Kind::Class if words[1].lo == at => {
                let span = span_of(&words);
                return Some(Span::new(above.unwrap_or(span.lo), span.hi));
            }
            _ => above = None,
        }
    }
    None
}

/// The text that a module starts with, and its imports of modules that aren't compiled: the name of
/// each, where that is, and a line that imports it.
pub fn start(source: &Source, file: usize) -> (Option<Span>, Vec<(Span, String)>) {
    let all = statements(source, file);
    let doc = all.first().filter(|words| words.iter().all(|word| word.kind == Kind::Str)).map(|words| span_of(words));
    let is_own = |name: &str| source.module(name).is_some_and(|file| !Source::is_library(file));
    let mut imports = vec![];
    for words in &all {
        let text = source.snippet(span_of(words));
        match words[0].kind {
            Kind::From => {
                let end = words.iter().position(|word| word.kind == Kind::Import).expect("the parser has read it");
                let module = span_of(&words[1..end]);
                let name = source.snippet(module);
                if !name.starts_with('.') && !is_own(name) {
                    imports.push((module, format!("{text}\n")));
                }
            }
            Kind::Import => {
                for part in words[1..].split(|word| word.kind == Kind::Comma) {
                    let name = part.split(|word| word.kind == Kind::As).next().expect("there is always one");
                    let module = span_of(name);
                    if !is_own(source.snippet(module)) {
                        imports.push((module, format!("import {}\n", source.snippet(span_of(part)))));
                    }
                }
            }
            _ => {}
        }
    }
    (doc, imports)
}
