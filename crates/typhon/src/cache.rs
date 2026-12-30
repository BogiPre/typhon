//! Keeps results for later runs, such as compiled programs. The files can be deleted at any time.
//!
//! They are in a folder of the project, so they go away with it. What belongs to no project is in one
//! folder for the user, and so is everything that can't be written into the project.
//!
//! What is kept gets run. But a project can come from anywhere, and others may write into its folder.
//! So every file ends with a seal, which depends on a random key. The key is in the folder of the
//! user, where nobody else can read it.

mod programs;

pub use programs::{Cache, Found};
use std::ffi::OsStr;
use std::fs;
use std::hash::{BuildHasher, DefaultHasher, Hasher, RandomState};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

/// The folder in a project.
const FOLDER: &str = ".typhon_cache";
/// The file with the key, in the folder of the user.
const KEY: &str = "key";
/// The number of this build of Typhon. Another one can make other code from the same program. The file
/// of Typhon wouldn't do: an update can replace it while a program runs.
const BUILD: &str = env!("TYPHON_BUILD");
/// The file that tells programs for backups to leave a folder out. Its first line is the same for
/// everyone: <https://bford.info/cachedir/>. By the whole text, [`empty`] knows a folder of Typhon.
const TAG: (&str, &str) = (
    "CACHEDIR.TAG",
    "Signature: 8a477f597d28d172789f06886806bc55\n\
     # Typhon keeps results here to start faster. `typhon clean` deletes them.\n",
);
/// The file that tells Git the same.
const IGNORED: (&str, &str) = (".gitignore", "*\n");
/// The most that a folder keeps. What wasn't used for the longest time makes room for new results.
const MOST_BYTES: u64 = 100_000_000;

/// What is kept under a name for the code in a folder, from the nearest place to the farthest.
pub fn find(folder: &Path, name: u128) -> impl Iterator<Item = Vec<u8>> {
    let (chosen, global) = (chosen(), global());
    let sealer = global.as_deref().and_then(key).map(sealer);
    // Looking for the file itself in each folder takes fewer calls than looking for the project.
    let own = folder.ancestors().filter(move |_| chosen.is_none()).map(|folder| folder.join(FOLDER));
    own.chain(global).filter_map(move |folder| {
        let sealer = sealer.clone()?;
        let mut bytes = read(&folder.join(file_name(name)), |result| result.len() <= MOST_BYTES)?;
        let found = bytes.split_off(bytes.len().checked_sub(size_of::<u64>())?);
        (found == seal(sealer, name, &bytes)).then_some(bytes)
    })
}

/// Keeps a result under a name for the code in a folder. If that fails, the next run does the work
/// again.
pub fn keep(folder: &Path, name: u128, mut bytes: Vec<u8>) {
    let Some(global) = global() else { return };
    let Some(sealer) = key(&global).or_else(|| new_key(&global)).map(sealer) else { return };
    bytes.extend(seal(sealer, name, &bytes));
    let own = if chosen().is_none() { own(folder) } else { None };
    let _ = own.into_iter().chain([global]).any(|folder| write(&folder, &file_name(name), &bytes).is_ok());
}

/// The folder for results in the project around a folder. A project starts at the nearest
/// `pyproject.toml`, or else at the top of its Git repository.
pub fn own(folder: &Path) -> Option<PathBuf> {
    let is_top = |folder: &&Path| ["pyproject.toml", ".git"].iter().any(|name| folder.join(name).exists());
    let own = folder.ancestors().find(is_top)?.join(FOLDER);
    // A link that came with the project could lead anywhere.
    (!own.is_symlink()).then_some(own)
}

/// The folder of the user.
pub fn global() -> Option<PathBuf> {
    chosen()
        .or_else(|| Some(variable("XDG_CACHE_HOME")?.join("typhon")))
        .or_else(|| Some(variable("HOME")?.join(".cache/typhon")))
}

/// The folder that somebody wants to have for everything.
fn chosen() -> Option<PathBuf> {
    variable("TYPHON_CACHE_DIR")
}

fn variable(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from)
}

/// Deletes everything that Typhon wrote into a folder, and returns how many bytes that were, or
/// `None` if the folder isn't tagged as one of Typhon.
pub fn empty(folder: &Path) -> io::Result<Option<u64>> {
    if fs::read(folder.join(TAG.0)).ok().as_deref() != Some(TAG.1.as_bytes()) {
        return Ok(None);
    }
    let (mut size, mut has_others) = (0, false);
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let (name, about) = (entry.file_name(), entry.metadata()?);
        if about.is_file() && (is_result(&name) || stem(&name) == KEY.as_bytes()) {
            fs::remove_file(entry.path())?;
            size += about.len();
        } else {
            has_others |= name != TAG.0 && name != IGNORED.0;
        }
    }
    if !has_others {
        [TAG, IGNORED].iter().for_each(|(name, _)| drop(fs::remove_file(folder.join(name))));
        // This fails if another process keeps something right now.
        let _ = fs::remove_dir(folder);
    }
    Ok(Some(size))
}

fn file_name(name: u128) -> String {
    format!("{name:032x}")
}

/// A name without the ending that it has while the file is written.
fn stem(name: &OsStr) -> &[u8] {
    name.as_encoded_bytes().split(|byte| *byte == b'.').next().unwrap_or_default()
}

/// Whether [`file_name`] made this name.
fn is_result(name: &OsStr) -> bool {
    stem(name).len() == 32 && stem(name).iter().all(u8::is_ascii_hexdigit)
}

fn key(folder: &Path) -> Option<Vec<u8>> {
    read(&folder.join(KEY), |key| key.len() == 16 && system::is_private(key))
}

fn new_key(folder: &Path) -> Option<Vec<u8>> {
    // Each state starts with random numbers from the system.
    let key = [0, 1].map(|part| RandomState::new().hash_one(part).to_le_bytes()).concat();
    write(folder, KEY, &key).ok().map(|()| key)
}

/// What every seal of this build starts with.
fn sealer(key: Vec<u8>) -> DefaultHasher {
    let mut hasher = DefaultHasher::new();
    hasher.write(&key);
    hasher.write(BUILD.as_bytes());
    hasher
}

/// The name is a part of it, so nobody can pass off one result as another by renaming it.
fn seal(mut sealer: DefaultHasher, name: u128, bytes: &[u8]) -> [u8; 8] {
    sealer.write_u128(name);
    sealer.write(bytes);
    sealer.finish().to_le_bytes()
}

/// Reads a file, but nothing else that can have a name, such as a pipe.
fn read(path: &Path, is_good: impl Fn(&fs::Metadata) -> bool) -> Option<Vec<u8>> {
    let mut file = system::open(path).ok()?;
    let about = file.metadata().ok().filter(|about| about.is_file() && is_good(about))?;
    let mut bytes = vec![0; about.len() as usize];
    file.read_exact(&mut bytes).ok()?;
    Some(bytes)
}

fn write(folder: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    if bytes.len() as u64 > MOST_BYTES {
        return Err(ErrorKind::FileTooLarge.into());
    }
    system::make_folder(folder)?;
    for (name, text) in [TAG, IGNORED] {
        match system::create(&folder.join(name)) {
            Ok(mut file) => file.write_all(text.as_bytes())?,
            Err(problem) if problem.kind() == ErrorKind::AlreadyExists => {}
            Err(problem) => return Err(problem),
        }
    }
    let file = folder.join(name);
    if !file.exists() {
        make_room(folder, bytes.len() as u64);
    }
    // Renaming makes sure that another process never sees half a file.
    let new = file.with_extension(std::process::id().to_string());
    let done = system::create(&new).and_then(|mut new| new.write_all(bytes)).and_then(|()| fs::rename(&new, &file));
    done.inspect_err(|_| drop(fs::remove_file(&new)))
}

/// Deletes old results until there is room for this many bytes.
fn make_room(folder: &Path, size: u64) {
    let result = |entry: fs::DirEntry| {
        let about = entry.metadata().ok().filter(|about| about.is_file() && is_result(&entry.file_name()))?;
        Some((about.accessed().ok()?, about.len(), entry.path()))
    };
    let mut results: Vec<_> = fs::read_dir(folder).into_iter().flatten().flatten().filter_map(result).collect();
    results.sort_unstable();
    let mut size = size + results.iter().map(|(_, size, _)| size).sum::<u64>();
    for (_, old, path) in results {
        if size <= MOST_BYTES {
            break;
        }
        // If this fails, another process was faster.
        let _ = fs::remove_file(path);
        size -= old;
    }
}

/// What every kind of system does in its own way.
mod system {
    use std::fs::{DirBuilder, File, Metadata, OpenOptions};
    use std::io;
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
    use std::path::Path;

    /// `O_NONBLOCK`. Without it, opening a pipe waits for somebody who writes into it.
    const NEVER_WAIT: i32 = if cfg!(target_os = "macos") { 0x4 } else { 0x800 };

    pub fn open(path: &Path) -> io::Result<File> {
        OpenOptions::new().read(true).custom_flags(NEVER_WAIT).open(path)
    }

    /// Whether a file belongs to this user, and nobody else can read or change it.
    pub fn is_private(file: &Metadata) -> bool {
        file.uid() == typhon_runtime::geteuid() && file.mode() & 0o077 == 0
    }

    /// Makes a file for this user alone. Fails if there is something with this name, even a link.
    pub fn create(path: &Path) -> io::Result<File> {
        OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)
    }

    /// Makes a folder for this user alone, unless it exists.
    pub fn make_folder(path: &Path) -> io::Result<()> {
        DirBuilder::new().recursive(true).mode(0o700).create(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{File, FileTimes};
    use std::time::{Duration, UNIX_EPOCH};

    #[test]
    fn a_seal_is_for_one_result() {
        let sealer = |key: u8| sealer(vec![key; 16]);
        let good = seal(sealer(1), 1, b"code");
        assert_eq!(good, seal(sealer(1), 1, b"code"));
        let others = [seal(sealer(2), 1, b"code"), seal(sealer(1), 2, b"code"), seal(sealer(1), 1, b"node")];
        assert!(!others.contains(&good));
    }

    #[test]
    fn the_oldest_results_make_room() {
        let folder = std::env::temp_dir().join(format!("typhon-room-{}", std::process::id()));
        write(&folder, KEY, b"").expect("it can be written");
        // Files that are only large on paper. The last one isn't a result.
        for (name, last_use) in [(&file_name(1)[..], 3), (&file_name(2), 1), (&file_name(3), 2), ("notes", 0)] {
            let file = File::create(folder.join(name)).expect("it can be made");
            file.set_len(MOST_BYTES / 3).expect("it can grow");
            let time = UNIX_EPOCH + Duration::from_secs(last_use);
            file.set_times(FileTimes::new().set_accessed(time)).expect("it can be older");
        }
        write(&folder, &file_name(4), b"new").expect("it can be written");
        assert!(write(&folder, &file_name(5), &vec![0; MOST_BYTES as usize + 1]).is_err());
        let is_there = |name: &str| folder.join(name).exists();
        assert_eq!([1, 2, 3, 4].map(|name| is_there(&file_name(name))), [true, false, true, true]);
        assert!([KEY, "notes", TAG.0, IGNORED.0].into_iter().all(is_there));
        fs::remove_dir_all(folder).expect("it exists");
    }
}
