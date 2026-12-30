//! The answers of `importlib.metadata`. They go into the program, because it can run where its
//! packages aren't.

use super::installed::normal;
use super::{Environment, Installed};
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::{fs, iter};
use typhon_syntax::Asked;

/// The function that gives the library its packages, as Python.
pub fn answers(environment: &Environment, roots: &[PathBuf], asked: &Asked) -> String {
    let uses = |names: &[&str]| asked.functions.iter().any(|function| names.contains(function));
    let wants_all = uses(&["Distribution", "distribution", "distributions"]);
    let wants_text = wants_all || uses(&["metadata"]);
    let wants_files = wants_all || uses(&["files", "packages_distributions"]);
    let mut code = String::from("\ndef _kept() -> list[tuple[str, dict[str, str], set[str]]]:\n    return [\n");
    let is_asked = |package: &Installed| {
        let stem = package.about.file_stem().unwrap_or_default().to_string_lossy();
        let name = normal(stem.split('-').next().unwrap_or_default());
        asked.packages.as_ref().is_none_or(|all| all.iter().any(|asked| normal(asked) == name))
    };
    let folders = roots.iter().chain(&environment.folders);
    for package in Installed::all(folders).iter().filter(|package| is_asked(package)) {
        let path = fs::canonicalize(&package.about).unwrap_or_else(|_| package.about.clone());
        let mut texts = String::new();
        for name in files_in(&package.about) {
            let is_text = ["METADATA", "PKG-INFO", ""].contains(&&name[..]);
            let is_list = ["RECORD", "SOURCES.txt", "installed-files.txt", "top_level.txt"].contains(&&name[..]);
            let is_wanted = match &name[..] {
                "entry_points.txt" => uses(&["entry_points"]),
                "requires.txt" => uses(&["requires"]),
                _ => is_text || is_list && wants_files,
            };
            if !is_wanted && !wants_all {
                continue;
            }
            let file = if name.is_empty() { package.about.clone() } else { package.about.join(&name) };
            let Ok(bytes) = fs::read(file) else { continue };
            let text = match String::from_utf8(bytes) {
                Ok(text) if !text.starts_with('\0') => {
                    let text = text.replace("\r\n", "\n").replace('\r', "\n");
                    // The rest is a description of the package, which can be long.
                    let head = text.split_inclusive('\n').take_while(|line| line.trim_end() != "").collect();
                    if is_text && !wants_text { head } else { text }
                }
                // Python says which byte is wrong when it reads this, so the library gets all of them.
                other => {
                    let bytes = other.map_or_else(|broken| broken.into_bytes(), String::into_bytes);
                    iter::once('\0').chain(bytes.into_iter().map(char::from)).collect()
                }
            };
            let _ = write!(texts, "{}: {}, ", literal(&name), literal(&text));
        }
        let missing: String = if wants_files { missing(package) } else { String::new() };
        let missing = if missing.is_empty() { "set()".into() } else { format!("{{{missing}}}") };
        let _ = writeln!(code, "        ({}, {{{texts}}}, {missing}),", literal(&path.to_string_lossy()));
    }
    code + "    ]\n"
}

/// The files that a package lists but that aren't there.
fn missing(package: &Installed) -> String {
    let site = package.about.parent().unwrap_or(Path::new(""));
    let all = package.files().into_iter().filter(|file| !site.join(file).exists());
    all.map(|file| literal(&file) + ", ").collect()
}

/// The names of all files in a folder and in those below it. A single file has no name in itself.
fn files_in(folder: &Path) -> Vec<String> {
    let mut all = if folder.is_file() { vec![String::new()] } else { vec![] };
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let (path, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
        if path.is_dir() {
            all.extend(files_in(&path).into_iter().map(|inner| format!("{name}/{inner}")));
        } else {
            all.push(name);
        }
    }
    all.sort_unstable();
    all
}

/// A text as Python writes it.
fn literal(text: &str) -> String {
    let mut code = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => code.extend(['\\', c]),
            '\n' => code += "\\n",
            c if c.is_control() => _ = write!(code, "\\u{:04x}", c as u32),
            c => code.push(c),
        }
    }
    code + "\""
}
