//! `typhon check --fix`: writes missing types, and applies all fixes that can't break a program
//! that works.
//!
//! A problem that is left after one round can have such a fix too, so this goes on until there are
//! no new ones.

use super::{Aim, Group, Left, MOST_ROUNDS, Project, with_typed_examples};
use crate::front;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use typhon_base::{Diagnostic, Source, Span};
use typhon_check::What;

/// The most rounds in which a fix can show that another type is missing.
const MOST_TURNS: usize = 4;

/// Completes a program that has these problems with the types that `typhon check --fix` would
/// write. Returns it with the problems that are left. All messages show the program as it is in the
/// file.
pub fn completed(source: Source, problems: Vec<Diagnostic>) -> Left {
    let lacks_types = problems.iter().any(|problem| problem.code == "E0204");
    // A type can also be too narrow, such as `float` for an `int`.
    let can_help = |problem: &Diagnostic| ["E0201", "E0202", "E0203"].contains(&problem.code);
    if !lacks_types && !problems.iter().any(can_help) || is_unreadable(&source) {
        return (source, problems);
    }
    match complete(&source, Aim::Run, lacks_types, false) {
        // If the source has all types, its own problems are shown.
        Ok(left) if left.1.is_empty() || lacks_types => left,
        _ => (source, problems),
    }
}

/// The same for nothing but the installed packages. The files of the user stay as they are.
pub fn with_typed_packages(source: Source, problems: Vec<Diagnostic>, strict: bool) -> Left {
    if !has_untyped_packages(&source, &problems) {
        return (source, problems);
    }
    complete(&source, Aim::Look, false, strict).unwrap_or((source, problems))
}

fn complete(source: &Source, aim: Aim, presumes: bool, strict: bool) -> Result<Left, String> {
    let mut project = Project::new(Path::new(source.path()))?;
    (project.aim, project.presumes) = (aim, presumes);
    let group = project.groups.pop().expect("a file has one");
    let mut left = project.fix_group(&group, strict)?;
    if left.1.is_empty() {
        left.0 = with_typed_examples(project.load(&group)?);
    }
    Ok(left)
}

fn has_untyped_packages(source: &Source, problems: &[Diagnostic]) -> bool {
    let is_one = |problem: &Diagnostic| {
        problem.code == "E0204" && source.files()[source.file_of(problem.main.span.lo)].is_installed
    };
    problems.iter().any(is_one) && !is_unreadable(source)
}

/// Whether the parser has problems that no type solves, such as a module that is missing.
fn is_unreadable(source: &Source) -> bool {
    let parsed = typhon_syntax::parse(source);
    parsed.is_err_and(|problems| problems.iter().any(|problem| problem.code != "E0204"))
}

impl Project {
    /// Finds all problems, and changes nothing.
    pub fn look(&mut self, strict: bool) -> Result<Vec<Left>, String> {
        self.aim = Aim::Look;
        let look = |group: &Group| {
            let source = with_typed_examples(self.source(group)?);
            let problems = front(&source, strict, false, |_| ()).err().unwrap_or_default();
            match has_untyped_packages(&source, &problems) {
                true => self.copy().fix_group(group, strict),
                false => Ok((source, problems)),
            }
        };
        self.groups.iter().map(look).collect()
    }

    /// Writes all types and applies all safe fixes. Returns what is left to do.
    pub fn fix(&mut self, strict: bool) -> Result<Vec<Left>, String> {
        let groups = std::mem::take(&mut self.groups);
        let all = groups.iter().map(|group| self.fix_group(group, strict)).collect::<Result<_, _>>()?;
        self.groups = groups;
        let disk = self.disk.clone();
        self.texts.retain(|path, _| !disk.is_installed(path));
        self.notes.retain(|note| !disk.is_installed(Path::new(&note.path)));
        self.mark_guesses();
        Ok(all)
    }

    fn fix_group(&mut self, group: &Group, strict: bool) -> Result<Left, String> {
        for turn in 1.. {
            let untyped = self.work_on(group)?;
            let (mut left, has_changed) = self.change_group(group, strict)?;
            if has_changed {
                left = self.without_none(group, strict, left)?;
            }
            // The search for types knows more about those that are missing.
            if !has_changed && !untyped.1.is_empty() {
                return Ok(untyped);
            }
            if !has_changed || left.1.is_empty() || turn == MOST_TURNS {
                return Ok(left);
            }
        }
        unreachable!("the last turn returns")
    }

    /// Applies safe fixes until there are no more. Returns whether there was one.
    fn change_group(&mut self, group: &Group, strict: bool) -> Result<(Left, bool), String> {
        for round in 0.. {
            let source = with_typed_examples(self.source(group)?);
            let problems = front(&source, strict, false, |_| ()).err().unwrap_or_default();
            let edits = if round < MOST_ROUNDS { self.safe_edits(&source, &problems) } else { vec![] };
            if edits.is_empty() {
                return Ok(((source, problems), round > 0));
            }
            let is_seen = |edits: &&Vec<(Span, String)>| {
                edits.iter().any(|(span, _)| !source.files()[source.file_of(span.lo)].is_installed)
            };
            self.fixed += edits.iter().filter(is_seen).count();
            self.edit(&source, edits.into_iter().flatten().collect());
        }
        unreachable!("the last round has no edits")
    }

    /// Removes `None` from the results that no longer need it. A function that got a test for
    /// `None` may not return `None`, and then its type is too wide for its callers.
    fn without_none(&mut self, group: &Group, strict: bool, mut left: Left) -> Result<Left, String> {
        let results = self.notes.iter().enumerate().filter(|(_, note)| note.what == What::Result);
        let results: Vec<usize> = results.map(|(at, _)| at).collect();
        for at in results {
            let note = self.notes[at].clone();
            let Some(narrow) = note.ty.strip_suffix(" | None") else { continue };
            let (source, problems) = &left;
            let is_asked = |problem: &Diagnostic| {
                problem.code == "E0206" && source.snippet(problem.main.span).contains(&format!("{}(", note.name))
            };
            let path = PathBuf::from(&note.path);
            let Some(before) = self.texts.get(&path).filter(|_| problems.iter().any(is_asked)).cloned() else {
                continue;
            };
            let start: usize = before.split_inclusive('\n').take(note.line - 1).map(str::len).sum();
            let (above, below) = before.split_at(start);
            let after = below.replacen(&format!(" -> {}", note.ty), &format!(" -> {narrow}"), 1);
            self.texts.insert(path.clone(), format!("{above}{after}"));
            let source = with_typed_examples(self.source(group)?);
            let problems = front(&source, strict, false, |_| ()).err().unwrap_or_default();
            if problems.len() < left.1.len() {
                left = (source, problems);
                self.notes[at].ty = narrow.to_string();
            } else {
                self.texts.insert(path, before);
            }
        }
        Ok(left)
    }

    /// The edits for each problem that has a safe fix, as long as they don't overlap.
    fn safe_edits(&self, source: &Source, problems: &[Diagnostic]) -> Vec<Vec<(Span, String)>> {
        let (mut all, mut taken) = (vec![], BTreeSet::new());
        let others = problems.iter().filter(|problem| match problem.code {
            // Missing types were handled by the search through the whole program.
            "E0204" => false,
            // An `assert` that isn't in the file would be confusing in a traceback.
            "E0206" => {
                let path = &source.files()[source.file_of(problem.main.span.lo)].path;
                !self.is_hidden(Path::new(path))
            }
            _ => true,
        });
        for help in others.filter_map(|problem| problem.help.as_ref()).filter(|help| help.is_safe) {
            // If the edit is there already, it didn't help.
            let is_new = |(span, text): &(Span, String)| {
                let file = source.file_of(span.lo);
                let before = &source.text_of(file)[..span.lo as usize - source.range(file).start];
                self.can_write(source, file) && !before.ends_with(text.as_str())
            };
            let is_free = |(span, _): &(Span, String)| taken.iter().all(|&(lo, hi)| span.hi <= lo || hi <= span.lo);
            if help.edits.is_empty() || !help.edits.iter().all(|edit| is_new(edit) && is_free(edit)) {
                continue;
            }
            taken.extend(help.edits.iter().map(|(span, _)| (span.lo, span.hi)));
            all.push(help.edits.clone());
        }
        all
    }
}
