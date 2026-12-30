//! What a program does without a word about it: it looks for signals that have come, if it has
//! functions for them, and calls what `sys.excepthook` has and what `atexit` knows at its end.

use super::*;

impl Parser<'_> {
    /// Looks for the function that calls those for signals.
    pub(super) fn find_watcher(&mut self) {
        self.watcher = self.hidden_function("signal", "_run_handlers");
    }

    fn hidden_function(&mut self, module: &str, name: &'static str) -> Option<Sym> {
        let file = self.source.module(module).filter(|&file| Source::is_library(file))?;
        let sym = self.tree.symbols.known(name);
        let is_there = self.files[file].is_read() && self.files[file].known.contains_key(&sym);
        is_there.then(|| self.of_library(file, name))
    }

    fn call_hidden(&mut self, callee: Sym) {
        let (id, span) = (self.open(), Span::new(self.tok.lo, self.tok.lo));
        let value = self.tree.add_made(Expr::Call { callee, args: List::default() }, span);
        self.close(id, StmtKind::Expr(value));
        self.tree.stmt_spans[id.0 as usize] = span;
    }

    /// Looks for signals, at a place that a program comes by again and again.
    pub(super) fn watch(&mut self) {
        if !self.in_library
            && let Some(watcher) = self.watcher
        {
            self.call_hidden(watcher);
        }
    }

    /// The same before a `return` with a call in it, as functions have that call themselves.
    pub(super) fn watch_return(&mut self) {
        if self.watcher.is_some() && !self.in_library {
            let (_, start) = self.source.line_at(self.tok.lo);
            if self.source.line_text(start).contains('(') {
                self.watch();
            }
        }
    }

    /// The last statements of the program.
    pub(super) fn at_exit(&mut self) {
        const HOOKS: &str = "builtins.hooks";
        let hook = self.hidden_function(HOOKS, "_run_excepthook");
        let first = hook.or_else(|| self.hidden_function(HOOKS, "_show_uncaught"));
        let functions = self.hidden_function("atexit", "_run_exitfuncs");
        let last = [first, functions, self.hidden_function(HOOKS, "_end_after_hook")];
        if last.iter().any(Option::is_some) {
            self.tree.at_exit = Some(self.next_stmt());
            last.into_iter().flatten().for_each(|run| self.call_hidden(run));
        }
    }
}
