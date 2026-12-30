//! Finds the files that a program imports.
//!
//! This follows every import, whether it runs or not. An unneeded file only costs a little time,
//! because the parser reads only what is really imported.

use crate::folders;
use crate::packages::{self, Environment};
use std::cell::{LazyCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::{fs, iter};
use typhon_base::{Source, Text, is_standard};

/// Modules that only the compiler knows. For any other name, a file next to the program comes
/// before Python's own module, as in Python.
pub const KNOWN: &[&str] = &["dataclasses", "__future__", "typing", "types", "abc", "collections.abc"];

/// Modules of the library that are built into Python, or that Python has loaded before it runs a
/// program. A file next to the program can't replace them.
const FIRST: &[&str] = &["builtins", "sys", "io", "os", "time", "math", "errno", "itertools"];

/// Reads one file.
pub type Read<'a> = &'a dyn Fn(&Path) -> io::Result<Text>;

/// Where imports look at some point of the program.
struct Search<'a> {
    disk: &'a Disk,
    read: Read<'a>,
    /// In the order of `sys.path`: the folders before the library, and those after it.
    before: Vec<Folder>,
    after: Vec<Folder>,
    /// Between those two. Most programs have no package, and then nobody looks for them.
    packages: Packages<'a>,
    /// Folders that the program only adds in a block that is over. Nobody knows whether that
    /// happens before another import does.
    unsure: Vec<Folder>,
    /// The files whose imports were followed.
    done: HashSet<usize>,
}

type Packages<'a> = LazyCell<Rc<Environment>, Box<dyn FnOnce() -> Rc<Environment> + 'a>>;

/// What was read so far. A program is loaded again for each round of the search for types, and
/// packages can have thousands of files.
#[derive(Default)]
pub struct Disk {
    files: RefCell<HashMap<PathBuf, String>>,
    folders: RefCell<HashMap<PathBuf, Rc<Names>>>,
    environments: RefCell<HashMap<PathBuf, Rc<Environment>>>,
    /// The files of packages for which something else is compiled than what is in them, such as
    /// one with the types from its stub.
    typed: RefCell<HashMap<PathBuf, Option<String>>>,
}

/// What is in a folder. Python looks there too instead of asking for one file after the other, so
/// a file has to have the same capital letters as its module, even if the system doesn't care.
#[derive(Default)]
struct Names {
    all: HashSet<OsString>,
    /// The files of modules without their Python code, such as `_speed.cpython-315-darwin.so` or
    /// `_speed.pyc`, by the names of the modules.
    compiled: HashMap<OsString, OsString>,
}

impl Names {
    /// Nothing is in a folder that nobody can read.
    fn of(folder: &Path) -> Names {
        // The folder of a program that is started right there has no name.
        let folder = if folder.as_os_str().is_empty() { Path::new(".") } else { folder };
        let mut names = Names::default();
        for name in fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.file_name()) {
            if let Some((module, _)) = name.to_str().and_then(|name| name.split_once('.'))
                && Path::new(&name).extension().is_some_and(|end| ["so", "pyd", "pyc"].iter().any(|&one| end == one))
            {
                names.compiled.insert(module.into(), name.clone());
            }
            names.all.insert(name);
        }
        names
    }
}

/// What is at a place that a module could have.
enum Found {
    /// A file, and whether it is the one of a package.
    File(PathBuf, bool, Text),
    /// A module that isn't written in Python.
    Compiled(PathBuf),
    /// A folder without an `__init__.py`. It is a package too, if there is nothing else.
    Folder(PathBuf),
    Nothing,
}

impl Disk {
    pub fn read(&self, path: &Path) -> io::Result<String> {
        if let Some(text) = self.files.borrow().get(path) {
            return Ok(text.clone());
        }
        let text = if self.is_installed(path) { packages::text(fs::read(path)?)? } else { fs::read_to_string(path)? };
        self.files.borrow_mut().insert(path.to_path_buf(), text.clone());
        Ok(text)
    }

    /// Whether a file is in one of the packages that were looked for so far.
    pub fn is_installed(&self, path: &Path) -> bool {
        self.environments.borrow().values().any(|packages| packages.site_of(path).is_some())
    }

    fn names(&self, folder: &Path) -> Rc<Names> {
        let mut known = self.folders.borrow_mut();
        known.entry(folder.to_path_buf()).or_insert_with(|| Rc::new(Names::of(folder))).clone()
    }

    /// The packages for the programs in a folder.
    fn environment(&self, folder: &Path) -> Rc<Environment> {
        let mut known = self.environments.borrow_mut();
        let find = || Rc::new(Environment::find(folder).unwrap_or_default());
        known.entry(folder.to_path_buf()).or_insert_with(find).clone()
    }

    fn typed(&self, packages: &Environment, module: &str, path: &Path, text: &str) -> Option<String> {
        let mut known = self.typed.borrow_mut();
        let find = || {
            let own = packages::own_text(module).map(String::from);
            own.or_else(|| typhon_syntax::with_types(text, &packages.stub(module, path)?))
        };
        known.entry(path.to_path_buf()).or_insert_with(find).clone()
    }
}

#[derive(Clone)]
struct Folder {
    path: PathBuf,
    /// Whether the program adds it itself.
    is_added: bool,
}

/// Adds all files that the program needs, and those that they need. Fails for a file that exists
/// but can't be read.
pub fn load(source: &mut Source) -> Result<(), String> {
    let root = Path::new(source.path()).parent().unwrap_or(Path::new("")).to_path_buf();
    // The same order as in Python.
    let roots: Vec<PathBuf> = [root].into_iter().chain(more_folders()).collect();
    let disk = Disk::default();
    load_from(source, &roots, &disk, &|path| disk.read(path).map(Text::from))
}

/// Why a file can't be read.
pub fn unreadable(path: &Path, problem: &io::Error) -> String {
    match problem.kind() {
        ErrorKind::InvalidData => format!("`{}` isn't UTF-8 text", path.display()),
        _ => format!("can't read `{}`: {problem}", path.display()),
    }
}

/// The folders where imports look after the folder of the program.
pub fn more_folders() -> Vec<PathBuf> {
    let all = std::env::var_os("PYTHONPATH").filter(|all| !all.is_empty());
    all.iter().flat_map(std::env::split_paths).collect()
}

/// The folder above a program that contains a module, although imports don't look there.
pub fn above(program: &str, module: &str) -> Option<PathBuf> {
    let program = fs::canonicalize(program).ok()?;
    let has_it = |folder: &&Path| {
        let file = folder.join(module.replace('.', "/"));
        file.with_extension("py").is_file() || file.join("__init__.py").is_file()
    };
    program.ancestors().skip(2).find(has_it).map(Path::to_path_buf)
}

/// Like [`load`], for imports that start in one of these folders.
pub fn load_from(source: &mut Source, roots: &[PathBuf], disk: &Disk, read: Read) -> Result<(), String> {
    let is_about = |source: &Source, file: usize| source.text_of(file).contains("doctest");
    if is_about(source, Source::MAIN) {
        add_examples(source);
    }
    let before = roots.iter().map(|path| Folder { path: path.clone(), is_added: false }).collect();
    let find = || roots.first().map(|folder| disk.environment(folder)).unwrap_or_default();
    let packages: Packages = LazyCell::new(Box::new(find));
    let mut search = Search { disk, read, before, after: vec![], packages, unsure: vec![], done: HashSet::new() };
    search.follow(source, Source::MAIN)?;
    // `testmod` always means the file that is run, even if another file calls it.
    if source.examples().is_none() && (Source::IMPORTED..source.files().len()).any(|file| is_about(source, file)) {
        add_examples(source);
    }
    for found in typhon_syntax::evaluated(source) {
        source.add_evaluated(&found.text, found.call, found.pieces);
        search.follow(source, source.files().len() - 1)?;
    }
    let unreached = typhon_syntax::unreached(source);
    for (span, in_block) in unreached.parts {
        source.leave_out(span, in_block);
    }
    source.leave_unasked(unreached.names);
    let metadata = source.module("importlib.metadata").expect("it is a part of the library");
    if source.wanted().contains(&metadata) {
        source.extend(metadata, &packages::answers(&search.packages, roots, &typhon_syntax::asked(source)));
    }
    if let Some(found) = typhon_syntax::packed(source) {
        source.add_packed(&found.text, found.calls);
    }
    if let Some(found) = typhon_syntax::timed(source) {
        source.add_timed(&found.text, found.all, found.pieces);
        return search.follow(source, source.files().len() - 1);
    }
    Ok(())
}

fn same_file(path: &Path, other: &Path) -> Result<(), String> {
    if fs::canonicalize(path).ok() == fs::canonicalize(other).ok() {
        return Ok(());
    }
    let (path, other) = (path.display(), other.display());
    Err(format!("only the running program knows whether an import means `{path}` or `{other}`"))
}

fn add_examples(source: &mut Source) {
    let found = typhon_syntax::examples(source);
    source.add_examples(&found.text, found.all);
}

/// The files that another file imports.
pub fn imported(source: &Source) -> HashSet<usize> {
    let files = Source::IMPORTED..source.files().len();
    files.flat_map(|file| typhon_syntax::modules(source, file)).filter_map(|(_, name)| source.module(&name)).collect()
}

impl Search<'_> {
    /// Adds what a file imports, and what all files after it import.
    fn follow(&mut self, source: &mut Source, first: usize) -> Result<(), String> {
        let mut file = first;
        while file < source.files().len() {
            self.visit(source, file)?;
            file = if file == Source::MAIN { Source::IMPORTED } else { file + 1 };
        }
        Ok(())
    }

    /// Adds what one file imports, in the order in which that happens. An imported file runs right
    /// there, and it can change where the imports after it look.
    fn visit(&mut self, source: &mut Source, file: usize) -> Result<(), String> {
        if !self.done.insert(file) {
            return Ok(());
        }
        let mut changes = folders::changes(source, file).into_iter().peekable();
        // Where the blocks end that have changes, and what was there before.
        let mut blocks: Vec<(usize, Vec<Folder>, Vec<Folder>)> = vec![];
        for (word, name) in typhon_syntax::modules(source, file) {
            let at = word.lo as usize - source.range(file).start;
            while let Some(change) = changes.next_if(|change| change.lo < at) {
                self.leave(&mut blocks, change.lo);
                self.change(source, change, &mut blocks)?;
            }
            self.leave(&mut blocks, at);
            // `a.b.c` also needs `a` and `a.b`.
            let ends = name.match_indices('.').map(|(at, _)| at).chain([name.len()]);
            for end in ends {
                let count = source.files().len();
                self.add(source, &name[..end])?;
                for new in count..source.files().len() {
                    self.visit(source, new)?;
                }
            }
        }
        for change in changes {
            self.leave(&mut blocks, change.lo);
            self.change(source, change, &mut blocks)?;
        }
        self.leave(&mut blocks, usize::MAX);
        Ok(())
    }

    /// Forgets the changes in blocks that end before this place.
    fn leave(&mut self, blocks: &mut Vec<(usize, Vec<Folder>, Vec<Folder>)>, at: usize) {
        while let Some((_, before, after)) = blocks.pop_if(|(hi, ..)| *hi <= at) {
            let now = [std::mem::replace(&mut self.before, before), std::mem::replace(&mut self.after, after)];
            self.unsure.extend(now.into_iter().flatten().filter(|folder| folder.is_added));
        }
    }

    fn change(
        &mut self,
        source: &mut Source,
        change: folders::Change,
        blocks: &mut Vec<(usize, Vec<Folder>, Vec<Folder>)>,
    ) -> Result<(), String> {
        if let Some(hi) = change.hi {
            blocks.push((hi, self.before.clone(), self.after.clone()));
        }
        source.add_folder(&change.folder);
        let folder = Folder { path: change.folder.into(), is_added: true };
        match change.index {
            None => self.after.push(folder),
            Some(index) if index <= self.before.len() => self.before.insert(index, folder),
            Some(index) => {
                let folder = folder.path.display();
                return Err(format!(
                    "the place {index} for `{folder}` in `sys.path` is between folders of Python itself"
                ));
            }
        }
        Ok(())
    }

    /// Adds the file or the folder with this name from the first of these places that has one.
    fn add(&self, source: &mut Source, name: &str) -> Result<(), String> {
        let first = name.split('.').next().unwrap_or(name);
        if first == "__main__" {
            // The file that is run was added already.
            return Ok(());
        }
        let known = source.module(name);
        if let Some(file) = known {
            source.want(file);
        }
        let is_own = |file: usize| !Source::is_library(file);
        if let Some(file) = known.filter(|&file| is_own(file)) {
            return self.check_same(source, name, file);
        }
        let is_in_library = name != first && source.module(first).is_some_and(|file| !is_own(file));
        if is_in_library || FIRST.contains(&first) || KNOWN.contains(&first) {
            return Ok(());
        }
        let found = match name.rsplit_once('.') {
            None => self.search(name, known.is_none() && !is_standard(name))?,
            Some((outer, own)) => match source.module(outer).map(|file| Path::new(&source.files()[file].path)) {
                // A module of a package is only looked for in the folder of the package.
                Some(path) if path.ends_with("__init__.py") => self.look(&path.with_file_name(own))?,
                // Without an `__init__.py`, the package is in every folder that has a part of it, or
                // in the place of its own that a project has.
                Some(path) if path.is_dir() => match self.search(name, true)? {
                    Found::Nothing => self.look(&path.join(own))?,
                    found => found,
                },
                // Nothing can be in a file, or in a package that isn't there.
                _ => Found::Nothing,
            },
        };
        // A program without packages doesn't look for them here either.
        let own_place = || LazyCell::get(&self.packages)?.own_place(name);
        let found = match (found, known) {
            (Found::Nothing, None) => own_place().map_or(Ok(Found::Nothing), |place| self.look(&place))?,
            (found, _) => found,
        };
        match found {
            Found::File(path, is_package, text) => self.add_file(source, name, &path, is_package, &text),
            Found::Compiled(path) => source.add_compiled(name, path.to_string_lossy()),
            Found::Folder(path) => self.add_file(source, name, &path, true, &String::new().into()),
            Found::Nothing => {}
        }
        Ok(())
    }

    /// Looks for a module in all folders. Nobody but the program itself can have one with a name
    /// that isn't free, because Python's own modules come before the packages.
    fn search(&self, name: &str, is_free: bool) -> Result<Found, String> {
        let own_path = name.replace('.', "/");
        let in_folder = |folder: &Folder| (folder.path.join(&own_path), folder.is_added);
        let packages = || self.packages.folders.iter().map(|folder| (folder.join(&own_path), false));
        let others = is_free.then(|| iter::once_with(packages).flatten().chain(self.after.iter().map(in_folder)));
        let mut rest = Found::Nothing;
        for (place, is_added) in self.before.iter().map(in_folder).chain(others.into_iter().flatten()) {
            match self.look(&place)? {
                Found::File(path, ..) if is_added && is_standard(name) => {
                    let path = path.display();
                    return Err(format!(
                        "`{path}` has the name of a module of Python, which can be there before its folder"
                    ));
                }
                Found::File(path, is_package, text) => {
                    self.check_unsure(&own_path, &path)?;
                    return Ok(Found::File(path, is_package, text));
                }
                Found::Compiled(path) => return Ok(Found::Compiled(path)),
                Found::Folder(path) if is_free && matches!(rest, Found::Nothing) => rest = Found::Folder(path),
                Found::Folder(_) | Found::Nothing => {}
            }
        }
        Ok(rest)
    }

    fn add_file(&self, source: &mut Source, name: &str, path: &Path, is_package: bool, text: &Text) {
        let shown = path.to_string_lossy();
        if let Some(file) = source.files().iter().position(|file| file.path == shown) {
            return source.name(name, file);
        }
        // A program without packages doesn't look for them here either.
        let packages = LazyCell::get(&self.packages).filter(|packages| packages.site_of(path).is_some());
        let Some(packages) = packages else { return source.add(shown, name, is_package, text) };
        // A text from an earlier round has them.
        let typed = text.written.is_none().then(|| self.disk.typed(packages, name, path, &text.text)).flatten();
        match typed {
            Some(typed) => {
                source.add(shown, name, is_package, &Text { text: typed, written: Some(text.text.clone()) });
            }
            None => source.add(shown, name, is_package, text),
        }
        source.set_installed();
    }

    fn look(&self, place: &Path) -> Result<Found, String> {
        let (Some(folder), Some(name)) = (place.parent(), place.file_name()) else { return Ok(Found::Nothing) };
        let names = self.disk.names(folder);
        let mut file = name.to_os_string();
        file.push(".py");
        let is_folder = names.all.contains(name) && place.is_dir();
        let whole = is_folder.then(|| (place.join("__init__.py"), true));
        let single = names.all.contains(&file).then(|| (folder.join(&file), false));
        // A link can lead nowhere, and then there is nothing for Python either.
        let mut files = whole.into_iter().chain(single).filter(|(path, _)| path.is_file());
        if let Some((path, is_package)) = files.next() {
            let text = (self.read)(&path).map_err(|problem| unreadable(&path, &problem))?;
            return Ok(Found::File(path, is_package, text));
        }
        let start =
            is_folder.then(|| self.disk.names(place).compiled.get(OsStr::new("__init__")).map(|file| place.join(file)));
        Ok(match start.flatten().or_else(|| Some(folder.join(names.compiled.get(name)?))) {
            Some(path) => Found::Compiled(path),
            None if is_folder => Found::Folder(place.to_path_buf()),
            None => Found::Nothing,
        })
    }

    /// Fails if a folder that could have been added by then has another module with this name.
    fn check_unsure(&self, name: &str, path: &Path) -> Result<(), String> {
        for folder in &self.unsure {
            if let Found::File(other, ..) = self.look(&folder.path.join(name))? {
                same_file(path, &other)?;
            }
        }
        Ok(())
    }

    /// Fails if another import of a module, which could run before this one, found another file.
    fn check_same(&self, source: &Source, name: &str, file: usize) -> Result<(), String> {
        if self.unsure.is_empty() && !self.before.iter().chain(&self.after).any(|folder| folder.is_added) {
            return Ok(());
        }
        for folder in self.before.iter().chain(&self.after).filter(|_| !name.contains('.')) {
            if let Found::File(other, ..) = self.look(&folder.path.join(name))? {
                return same_file(Path::new(&source.files()[file].path), &other);
            }
        }
        Ok(())
    }
}
