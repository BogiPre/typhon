//! `warnings.showwarning = show`, which puts another function in the place of one in the library.
//! What `sys.excepthook` has then runs at the end of the program.
//!
//! A program that does this gets the function from a variable each time.

use super::*;

/// A function that a program can replace.
#[derive(Clone, Copy)]
pub(super) struct Replaced {
    /// How a program writes it, with its module.
    whole: &'static str,
    /// The file of the library with what follows.
    home: &'static str,
    /// The variable that has it, the function that sets that one, and both as a text.
    variable: &'static str,
    setter: &'static str,
    pub names: &'static str,
}

const ALL: [Replaced; 3] = [
    Replaced {
        whole: "sys.excepthook",
        home: "builtins.hooks",
        variable: "_excepthook",
        setter: "_set_excepthook",
        names: "_excepthook _set_excepthook _run_excepthook _end_after_hook",
    },
    Replaced {
        whole: "warnings.formatwarning",
        home: "warnings",
        variable: "_formatwarning",
        setter: "_set_formatwarning",
        names: "_formatwarning _set_formatwarning",
    },
    Replaced {
        whole: "warnings.showwarning",
        home: "warnings",
        variable: "_showwarning",
        setter: "_set_showwarning",
        names: "_showwarning _set_showwarning",
    },
];

/// Those that a text replaces.
pub(super) fn all_in(text: &str) -> impl Iterator<Item = Replaced> {
    ALL.into_iter().filter(|one| redirected::place_set(text, one.whole).is_some())
}

impl Parser<'_> {
    /// The variable for a function in a file of the library that the program replaces.
    pub(super) fn replaced(&mut self, file: usize, name: Sym) -> Option<Sym> {
        if self.replaced.is_empty() || self.in_library {
            return None;
        }
        let module = &self.source.files()[file].module;
        let is_it = |one: &&Replaced| one.whole.split_once('.') == Some((module, self.tree.symbols.name(name)));
        let &Replaced { home, variable, .. } = self.replaced.iter().find(is_it)?;
        let home = self.source.module(home).filter(|_| Source::is_library(file))?;
        Some(self.of_library(home, variable))
    }

    /// `warnings.showwarning = show`, from the `=` on, if that is what stands before it.
    pub(super) fn replace(&mut self, id: StmtId, target: ExprId) -> Result<bool> {
        let Expr::Name(sym) = self.tree[target] else { return Ok(false) };
        if self.in_library || !self.is(Kind::Assign) {
            return Ok(false);
        }
        for one in self.replaced.clone() {
            let Some(file) = self.source.module(one.home).filter(|&file| self.files[file].is_read()) else { continue };
            if self.of_library(file, one.variable) != sym {
                continue;
            }
            self.advance();
            let value = self.expression()?;
            if self.is(Kind::Assign) {
                return unsupported("setting this and something else at once is", self.span());
            }
            let setter = self.of_library(file, one.setter);
            let call = self.call_with(setter, &[value], self.tree.span(target).lo);
            self.close(id, StmtKind::Expr(call));
            return Ok(true);
        }
        Ok(false)
    }
}
