//! What a file gives to those that import it: also names that it has imported itself, and with
//! `import *` those in its `__all__`.

use super::inner::Bound;
use super::*;
use std::borrow::Cow;

impl Parser<'_> {
    /// What a file has under a name that it imports, if that is a module or if it only means
    /// something to the parser. The library keeps its own imports for itself.
    pub(super) fn passed_on(&self, file: usize, name: Sym) -> Option<Bound> {
        let to = self.files[file].stands_for(name).filter(|_| !Source::is_library(file))?;
        (!matches!(to, Bound::Same(_))).then_some(to)
    }

    /// `from module import *`: what is in `__all__`, or else everything that doesn't start with `_`.
    pub(super) fn import_all(&mut self, file: usize, star: Span) -> Result<()> {
        let names = &self.files[file];
        let mut all: Vec<(Sym, Sym)> = names.known.iter().map(|(&name, &own)| (own, name)).collect();
        all.retain(|(own, _)| names.has(*own));
        all.sort_by_key(|(own, _)| own.0);
        let mut all: Vec<Sym> = all.into_iter().map(|(_, name)| name).collect();
        if !Source::is_library(file) {
            for name in names.imported() {
                // `a.b` makes a name for `b` that nobody can write.
                if self.tree.symbols.known(self.tree.symbols.name(name)) == name {
                    all.push(name);
                }
            }
        }
        let chosen = self.chosen(file, star)?;
        let is_given = |name: &Sym| match &chosen {
            Some(chosen) => chosen.contains(name),
            None => !self.tree.symbols.name(*name).starts_with('_'),
        };
        all.retain(is_given);
        // A module of a package can be in there without an import.
        let others: Vec<Sym> = chosen.into_iter().flatten().filter(|name| !all.contains(name)).collect();
        for sym in all.into_iter().chain(others) {
            let (id, name) = (self.open(), Name { sym, at: star.lo });
            self.import_from(id, file, name, name, star.lo)?;
        }
        Ok(())
    }

    /// The names in the `__all__` of a file, if it has one.
    fn chosen(&mut self, file: usize, star: Span) -> Result<Option<Vec<Sym>>> {
        let range = self.source.range(file);
        if Source::is_library(file) || !self.source.text_of(file).contains("__all__") {
            return Ok(None);
        }
        let tokens = self.tokens(Span::new(range.start as u32, range.end as u32));
        let mut chosen = None;
        for line in tokens.split(|token| matches!(token.kind, Kind::Newline | Kind::Semicolon)) {
            let start = line.iter().position(|token| !matches!(token.kind, Kind::Indent | Kind::Dedent));
            let line = &line[start.unwrap_or(line.len())..];
            if line.first().is_none_or(|first| self.tree.symbols.name(first.sym) != "__all__") {
                continue;
            }
            let assign = line.iter().position(|token| matches!(token.kind, Kind::Assign | Kind::PlusEq));
            let names = assign.map(|at| self.listed_in(file, &line[at + 1..], star)).transpose()?.flatten();
            let Some(names) = names else {
                let file = &self.source.files()[file].module;
                return unsupported(
                    &format!("importing everything from `{file}`, with an `__all__` like that, is"),
                    star,
                );
            };
            let is_first = assign.is_some_and(|at| line[at].kind == Kind::Assign);
            let before = chosen.filter(|_| !is_first).unwrap_or_default();
            chosen = Some([before, names].concat());
        }
        Ok(chosen)
    }

    /// The names in a value like `["one", "two"] + other.__all__`.
    fn listed_in(&mut self, file: usize, value: &[Token], star: Span) -> Result<Option<Vec<Sym>>> {
        let mut names = vec![];
        for at in 0..value.len() {
            let next = |kind| value.get(at + 1).is_some_and(|token| token.kind == kind);
            match value[at].kind {
                Kind::Str => {
                    let Cow::Borrowed(text) = self.lexer.text_value(value[at])? else { return Ok(None) };
                    names.push(self.tree.symbols.known(text));
                }
                Kind::Name if next(Kind::Dot) => {
                    let Some(&other) = self.files[file].modules.get(&value[at].sym) else { return Ok(None) };
                    names.extend(self.chosen(other, star)?.unwrap_or_default());
                }
                Kind::Name if at == 0 || value[at - 1].kind != Kind::Dot => return Ok(None),
                Kind::Name if self.tree.symbols.name(value[at].sym) != "__all__" => return Ok(None),
                Kind::Name | Kind::Dot | Kind::Plus | Kind::Star | Kind::Comma => {}
                Kind::OpenBracket | Kind::CloseBracket | Kind::OpenParen | Kind::CloseParen => {}
                _ => return Ok(None),
            }
        }
        Ok(Some(names))
    }
}
