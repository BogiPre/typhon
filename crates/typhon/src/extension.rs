//! `typhon build --extension`: compiled modules that Python imports like its own.

mod glue;
mod text;

use crate::{checked, front, modules, report, usage};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use typhon_base::{Diagnostic, Source, Text};
use typhon_llvm::{Library, build_further, build_library, shared_name};

/// The file that calls the modules for Python. Nobody sees its name.
const GLUE: &str = "<python>";

/// How Python 3.15 and later versions recognise a compiled module that works for all of them.
const ENDING: &str = "abi3t.so";

/// Compiles a file or all files of a package. `except` has the names of modules that stay as they
/// are.
pub fn build(path: &str, output: Option<&str>, except: &[String]) -> ExitCode {
    let (root, names) = match find(Path::new(path), except) {
        Ok(found) => found,
        Err(problem) => return usage(&problem),
    };
    let output = output.map_or(root.clone(), PathBuf::from);
    let read = |path: &Path| fs::read_to_string(root.join(path)).map(Text::from);
    let imports: String = names.iter().map(|name| format!("import {name}\n")).collect();
    let source = match load(&imports, &read) {
        Ok(source) => source,
        Err(problem) => return usage(&problem),
    };
    let glue = match write(&source, &names) {
        Ok(glue) => glue,
        Err(problems) => return report(&source, &problems),
    };
    let source = load(&glue.text, &read).expect("all of its modules were there before");
    let library = Library { modules: &names, code: &glue.code, exports: &glue.exports };
    let file_of = |name: &str| {
        let file = output.join(name.replace('.', "/"));
        let is_package = root.join(name.replace('.', "/")).join("__init__.py").is_file();
        let file = if is_package { file.join("__init__") } else { file };
        file.with_extension(ENDING)
    };
    let shared =
        if names.len() == 1 { file_of(&names[0]) } else { output.join(shared_name(&names)).with_extension(ENDING) };
    let made = front(&source, false, true, |program| -> Result<(), String> {
        make_folder(&shared)?;
        build_library(program, &source, &library, &shared)?;
        say!("{}\n", shared.display());
        for name in names.iter().filter(|_| names.len() > 1) {
            let file = file_of(name);
            make_folder(&file)?;
            build_further(name, &names, &file)?;
            say!("{}\n", file.display());
        }
        Ok(())
    });
    match made {
        Ok(Ok(())) => ExitCode::SUCCESS,
        Ok(Err(problem)) => usage(&problem),
        Err(problems) => report(&source, &problems),
    }
}

fn make_folder(file: &Path) -> Result<(), String> {
    let folder = file.parent().unwrap_or(Path::new(""));
    fs::create_dir_all(folder).map_err(|problem| format!("can't make `{}`: {problem}", folder.display()))
}

/// The folder where the imports start, and the names of all modules in a file or a folder. A folder
/// that isn't a package is where they start.
fn find(path: &Path, except: &[String]) -> Result<(PathBuf, Vec<String>), String> {
    let mut files = vec![];
    let mut root = path;
    if path.is_dir() {
        collect(path, &mut files)?;
    } else {
        fs::metadata(path).map_err(|problem| modules::unreadable(path, &problem))?;
        files.extend(is_code(path).then(|| path.to_path_buf()));
        root = path.parent().unwrap_or(Path::new(""));
    }
    while root.join("__init__.py").is_file() {
        root = root.parent().unwrap_or(Path::new(""));
    }
    let name_of = |file: &PathBuf| {
        let inside = file.with_extension("");
        let parts = inside.strip_prefix(root).unwrap_or(&inside).iter().filter(|part| *part != "__init__");
        parts.map(|part| part.to_string_lossy()).collect::<Vec<_>>().join(".")
    };
    let mut names: Vec<String> = files.iter().map(name_of).collect();
    // Python runs this one as a program, for which it needs the text.
    names.retain(|name| !name.ends_with("__main__") && !except.contains(name));
    names.sort();
    match names.iter().find(|name| !name.is_ascii()) {
        Some(name) => Err(format!("a compiled module needs a name of ASCII letters, and this is `{name}`")),
        None if names.is_empty() => Err(format!("there is nothing to compile in `{}`", path.display())),
        None => Ok((root.to_path_buf(), names)),
    }
}

fn is_code(path: &Path) -> bool {
    path.extension().is_some_and(|end| end == "py")
}

/// All files with Python code in a folder, and in those inside of it that are packages.
fn collect(folder: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(folder).map_err(|problem| modules::unreadable(folder, &problem))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.join("__init__.py").is_file() {
            collect(&path, files)?;
        } else if is_code(&path) {
            files.push(path);
        }
    }
    Ok(())
}

fn load(text: &str, read: modules::Read) -> Result<Source, String> {
    let mut source = Source::new(GLUE, text.to_string());
    source.lets_python_in();
    modules::load_from(&mut source, &[PathBuf::new()], read)?;
    Ok(source)
}

/// Writes what stands between the modules and Python.
fn write(source: &Source, names: &[String]) -> Result<glue::Glue, Vec<Diagnostic>> {
    front(source, false, false, |_| ())?;
    let (tree, checked) = checked(source)?;
    let files = source.files();
    let own: Vec<usize> = names.iter().filter_map(|name| source.module(name)).collect();
    if let Some(file) = (Source::IMPORTED..files.len()).find(|file| !own.contains(file)) {
        // Python would have a second copy of everything in it.
        let title = format!("compiled modules need `{}`, which stays as it is", files[file].module);
        let start = source.range(file).start as u32;
        return Err(vec![Diagnostic::new("E0902", title, typhon_base::Span::new(start, start), "")]);
    }
    glue::write(source, &tree, &checked, &own)
}

/// What is wrong with a module that has this text.
#[cfg(test)]
pub fn problems(text: &str) -> Vec<Diagnostic> {
    let read = |path: &Path| match path.to_str() {
        Some("example.py") => Ok(Text::from(text.to_string())),
        _ => Err(std::io::ErrorKind::NotFound.into()),
    };
    let source = load("import example\n", &read).expect("there is only one file");
    write(&source, &["example".into()]).err().unwrap_or_default()
}
