//! `typhon clean`: deletes what Typhon has kept for later runs.

use crate::{cache, modules, usage};
use std::path::Path;
use std::process::ExitCode;

/// Cleans up the project around a path, and with `all` also what belongs to no project.
pub fn clean(path: &str, all: bool) -> ExitCode {
    let own = match std::fs::canonicalize(path) {
        Ok(path) => cache::own(&path),
        Err(problem) => return usage(&modules::unreadable(Path::new(path), &problem)),
    };
    if own.is_none() && !all {
        return usage(&format!(
            "no project around `{path}` keeps results; `typhon clean --all` removes those outside of projects"
        ));
    }
    let global = cache::global().filter(|_| all);
    let folders: Vec<_> = own.into_iter().chain(global).filter(|folder| folder.exists()).collect();
    if folders.is_empty() {
        say!("There is nothing to remove\n");
    }
    let here = std::env::current_dir().unwrap_or_default();
    let mut status = ExitCode::SUCCESS;
    for folder in folders {
        let shown = folder.strip_prefix(&here).unwrap_or(&folder).display();
        match cache::empty(&folder) {
            Ok(Some(size)) => say!("Removed {} from {shown}\n", in_words(size)),
            Ok(None) => status = usage(&format!("`{shown}` stays, because it has no `CACHEDIR.TAG` of Typhon")),
            Err(problem) => status = usage(&format!("can't empty `{shown}`: {problem}")),
        }
    }
    status
}

fn in_words(bytes: u64) -> String {
    if bytes < 1_000_000 { format!("{} KB", bytes.div_ceil(1000)) } else { format!("{:.1} MB", bytes as f64 / 1e6) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_short() {
        assert_eq!([0, 1, 340_000, 12_440_000].map(in_words), ["0 KB", "1 KB", "340 KB", "12.4 MB"]);
    }
}
