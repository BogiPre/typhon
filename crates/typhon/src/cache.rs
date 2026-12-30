//! Keeps compiled programs for later runs, in one file for each source file. The files can be
//! deleted at any time.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use typhon_base::{Hasher, Source};
use typhon_native::Program;

/// The oldest programs make room for new ones.
const MOST_FILES: usize = 200;
/// Compiling fewer bytes than this is quicker than looking for an earlier result.
const SMALLEST: usize = 1000;

pub struct Cache {
    file: PathBuf,
    /// The fingerprint of the source and of the compiler.
    fingerprint: [u8; 16],
}

/// What the cache has for a source file.
pub enum Found {
    /// Exactly this program.
    Same(Program),
    /// An earlier version of the program. `None` if there is none, or if another compiler made it.
    Other(Option<Program>),
}

impl Cache {
    /// Finds the cache file for a program, unless the program is small or there is no home folder.
    pub fn new(source: &Source) -> Option<Cache> {
        let files = || (0..source.files().len()).filter(|&file| !Source::is_library(file));
        if files().map(|file| source.text_of(file).len()).sum::<usize>() < SMALLEST {
            return None;
        }
        let path = fs::canonicalize(source.path()).ok()?;
        let mut hasher = Hasher::default();
        hasher.add_bytes(path.as_os_str().as_encoded_bytes());
        let file = folder()?.join(format!("{:032x}", hasher.finish()));
        let mut hasher = compiler()?;
        // A program can read this path with `__file__`.
        hasher.add_bytes(source.full_path(Source::MAIN).as_bytes());
        for file in files() {
            hasher.add_bytes(source.files()[file].path.as_bytes());
            hasher.add_bytes(source.text_of(file).as_bytes());
        }
        Some(Cache { file, fingerprint: hasher.finish().to_le_bytes() })
    }

    pub fn find(&self) -> Found {
        let Some(bytes) = fs::read(&self.file).ok() else { return Found::Other(None) };
        let program = |bytes: &[u8]| {
            // Another build of the compiler could have made other code from the same function.
            let (made_by, rest) = bytes.split_at_checked(16)?;
            (made_by == compiler()?.finish().to_le_bytes()).then(|| Program::load(rest))?
        };
        match bytes.split_at_checked(16) {
            Some((fingerprint, rest)) if fingerprint == self.fingerprint => {
                program(rest).map_or(Found::Other(None), Found::Same)
            }
            Some((_, rest)) => Found::Other(program(rest)),
            None => Found::Other(None),
        }
    }

    /// Keeps a program for the next run. If that fails, the next run compiles it again.
    pub fn keep(&self, program: &Program) {
        let _ = self.write(program);
    }

    fn write(&self, program: &Program) -> Option<()> {
        let folder = self.file.parent()?;
        create(folder).ok()?;
        if !self.file.exists() {
            make_room(folder);
        }
        let bytes = [&self.fingerprint, &compiler()?.finish().to_le_bytes(), &program.save()[..]].concat();
        // Renaming makes sure that another process never sees half a file.
        let new = self.file.with_extension(std::process::id().to_string());
        fs::write(&new, bytes).and_then(|()| fs::rename(&new, &self.file)).ok()
    }
}

/// Makes a folder that only the user can read or change, because the files in it are run. On Windows,
/// the folder around it already is like that.
fn create(folder: &Path) -> std::io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.recursive(true).create(folder)
}

fn make_room(folder: &Path) {
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    // Only files with names that `Cache::new` makes.
    let is_ours = |file: &fs::DirEntry| {
        let name = file.file_name();
        let name = name.as_encoded_bytes().split(|b| *b == b'.').next().unwrap_or_default();
        name.len() == 32 && name.iter().all(u8::is_ascii_hexdigit)
    };
    let age = |file: fs::DirEntry| Some((file.metadata().ok()?.modified().ok()?, file.path()));
    let mut files: Vec<_> = files.filter(is_ours).filter_map(age).collect();
    files.sort_unstable();
    let extra = (files.len() + 1).saturating_sub(MOST_FILES);
    files.iter().take(extra).for_each(|(_, path)| drop(fs::remove_file(path)));
}

fn folder() -> Option<PathBuf> {
    let set = |name| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    set("TYPHON_CACHE_DIR")
        .or_else(|| Some(set(if cfg!(windows) { "LOCALAPPDATA" } else { "XDG_CACHE_HOME" })?.join("typhon")))
        .or_else(|| Some(set("HOME")?.join(".cache/typhon")))
}

/// Identifies this build of Typhon.
fn compiler() -> Option<Hasher> {
    let path = std::env::current_exe().ok()?;
    let file = fs::metadata(&path).ok()?;
    let mut hasher = Hasher::default();
    hasher.add_bytes(path.as_os_str().as_encoded_bytes());
    hasher.add(file.len());
    // Some systems don't know when a file was created.
    for time in [file.modified(), file.created()] {
        let time = time.ok().and_then(|time| time.duration_since(UNIX_EPOCH).ok());
        hasher.add(time.map_or(0, |time| time.as_nanos() as u64));
    }
    Some(hasher)
}
