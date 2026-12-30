//! Turns a program into a file that runs on its own, as fast as LLVM can make it.
//!
//! The program goes to `clang` as text. So LLVM isn't a dependency, any version since `OLDEST`
//! works, and the text is easy to inspect.

#![forbid(unsafe_code)]

mod chosen;
mod function;
mod growing;
mod here;
mod index;
mod known;
mod late;
mod module;
mod parts;
mod python;
mod sums;
mod text;
mod trial;

use std::ffi::OsStr;
use std::io::{ErrorKind, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use typhon_base::Source;

pub use python::{Export, Library, shared_name};

/// The runtime, compiled by `build.rs`.
const RUNTIME: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/runtime.o"));

/// The first version of `clang` that understands the text. Apple numbers its versions differently.
const OLDEST: u32 = 18;
const OLDEST_OF_APPLE: u32 = 17;

/// The program as LLVM's text.
pub fn text(program: &typhon_lower::Program, source: &Source) -> String {
    module::text(program, source, None)
}

/// Compiles the program to `output`. If that fails, the error says why.
pub fn build(program: &typhon_lower::Program, source: &Source, output: &Path) -> Result<(), String> {
    link(&text(program, source), output, &[])
}

/// Compiles the program to a file that Python imports. If there are several modules, each of them
/// needs one from [`build_further`] too.
pub fn build_library(
    program: &typhon_lower::Program,
    source: &Source,
    library: &Library,
    output: &Path,
) -> Result<(), String> {
    let name = match library.modules {
        [alone] => alone.clone(),
        several => shared_name(several),
    };
    let text = module::text(program, source, Some(library));
    let list = output.with_extension(format!("{}.map", std::process::id()));
    let entry = python::entry_of(&name);
    // Nobody else can use anything of it.
    let written = std::fs::write(&list, format!("{{ global: {entry}; local: *; }};"));
    let result = written.map_err(|problem| format!("can't write next to `{}`: {problem}", output.display()));
    let result = result.and_then(|()| match cfg!(target_os = "macos") {
        true => link(&text, output, &[SHARED, &[&format!("-Wl,-exported_symbol,_{entry}")]].concat()),
        false => link(&text, output, &[SHARED, &[&format!("-Wl,--version-script={}", list.display())]].concat()),
    });
    let _ = std::fs::remove_file(&list);
    result
}

/// Compiles the file for a module whose code is in the one from [`build_library`].
pub fn build_further(module: &str, modules: &[String], output: &Path) -> Result<(), String> {
    let missing: &[&str] = if cfg!(target_os = "macos") { &["-Wl,-undefined,dynamic_lookup"] } else { &["-s"] };
    let args = SHARED.iter().chain(missing).map(OsStr::new).chain([OsStr::new("-o"), output.as_os_str()]);
    clang(&python::further(module, modules), args).map(|_| ())
}

/// What makes a file that others load. It works on all versions of macOS that Python supports.
const SHARED: &[&str] = match cfg!(target_os = "macos") {
    // Other than a library, a bundle doesn't say where it was made.
    true => &["-bundle", "-fPIC", "-mmacosx-version-min=11.0"],
    false => &["-shared", "-fPIC"],
};

fn link(text: &str, output: &Path, more: &[&str]) -> Result<(), String> {
    let runtime = output.with_extension(format!("{}.o", std::process::id()));
    let written = std::fs::write(&runtime, RUNTIME);
    let result = written.map_err(|problem| format!("can't write next to `{}`: {problem}", output.display()));
    let strip = if cfg!(target_os = "macos") { ["-Wl,-dead_strip", "-Wl,-x"] } else { ["-Wl,--gc-sections", "-s"] };
    let libraries: &[&str] = if cfg!(target_os = "linux") { &["-lgcc_s", "-lm"] } else { &[] };
    let (output, object) = (output.as_os_str(), runtime.as_os_str());
    let args = strip.iter().chain(more).map(OsStr::new).chain([OsStr::new("-o"), output, object]);
    let result = result.and_then(|()| clang(text, args.chain(libraries.iter().map(OsStr::new))));
    let _ = std::fs::remove_file(&runtime);
    result.map(|_| ())
}

/// The machine code of [`build`], as readable text.
pub fn assembly(program: &typhon_lower::Program, source: &Source) -> Result<String, String> {
    clang(&text(program, source), ["-S", "-o", "-"].map(OsStr::new).into_iter())
}

fn clang<'a>(text: &str, args: impl Iterator<Item = &'a OsStr>) -> Result<String, String> {
    let mut clang = Command::new("clang");
    // Python rounds after every operation, so none may be merged into one.
    clang.args(["-O3", "-ffp-contract=off", "-Wno-override-module"]);
    clang.args(["-x", "ir", "-", "-x", "none"]).args(args);
    clang.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = clang.spawn().map_err(|problem| match problem.kind() {
        ErrorKind::NotFound if cfg!(target_os = "macos") => {
            "`typhon build` needs `clang`; `xcode-select --install` brings it".to_string()
        }
        ErrorKind::NotFound => "`typhon build` needs `clang`; your system's packages have it".to_string(),
        _ => format!("can't start `clang`: {problem}"),
    })?;
    // If `clang` stops early, its own message is the one that matters.
    let _ = child.stdin.take().expect("it was just set up").write_all(text.as_bytes());
    let result = child.wait_with_output().map_err(|problem| format!("lost `clang`: {problem}"))?;
    if result.status.success() {
        return Ok(String::from_utf8_lossy(&result.stdout).into_owned());
    }
    if let Some(problem) = Command::new("clang")
        .arg("--version")
        .output()
        .ok()
        .and_then(|version| too_old(&String::from_utf8_lossy(&version.stdout)))
    {
        return Err(problem);
    }
    Err(format!("`clang` couldn't compile the program:\n{}", String::from_utf8_lossy(&result.stderr).trim_end()))
}

/// The message for a `clang` that is too old, from the output of `clang --version`.
fn too_old(version: &str) -> Option<String> {
    let (name, numbers) = version.lines().next()?.split_once("version ")?;
    let found: u32 = numbers.split('.').next()?.parse().ok()?;
    let oldest = if name.contains("Apple") { OLDEST_OF_APPLE } else { OLDEST };
    (found < oldest).then(|| format!("`typhon build` needs `clang` {oldest} or newer, and this one is {found}"))
}

#[cfg(test)]
mod tests {
    use super::too_old;

    #[test]
    fn old_versions_are_named() {
        let says = |text| too_old(text).unwrap_or_default();
        assert_eq!(
            says("Ubuntu clang version 14.0.0-1ubuntu1.1\nTarget: x86_64-pc-linux-gnu"),
            "`typhon build` needs `clang` 18 or newer, and this one is 14"
        );
        assert_eq!(
            says("Apple clang version 16.0.0 (clang-1600.0.26.6)"),
            "`typhon build` needs `clang` 17 or newer, and this one is 16"
        );
        for good in [
            "Debian clang version 19.1.7 (3+b1)",
            "Apple clang version 17.0.0 (clang-1700.0.13.5)",
            "clang version 18.1.3",
            "",
            "clang",
        ] {
            assert_eq!(too_old(good), None, "{good}");
        }
    }
}
