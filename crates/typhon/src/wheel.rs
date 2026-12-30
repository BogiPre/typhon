//! `typhon build --wheel`, `--sdist` and `--editable`. A typed Python program does the work, and Typhon runs it
//! like any other.

use crate::{modules, run};
use std::process::ExitCode;
use typhon_base::{Source, Text};

/// Packs the project in a folder. `kind` says what to make of it.
pub fn build(kind: &str, folder: &str, output: Option<&str>) -> ExitCode {
    // The program starts it again for the modules.
    let typhon = std::env::current_exe().expect("the system knows what runs");
    let name = "wheel.py";
    let args = [name, &typhon.to_string_lossy(), kind, folder, output.unwrap_or("")];
    let mut source = Source::new(name, include_str!("wheel.py").to_string());
    modules::load_from(&mut source, &[], &|path| std::fs::read_to_string(path).map(Text::from))
        .expect("it only needs the library");
    run::run(&source, args.map(String::from).to_vec())
}
