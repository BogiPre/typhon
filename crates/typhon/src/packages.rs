//! The packages that uv, pip, Poetry, PDM, Hatch or conda have installed for a program.
//!
//! All of them leave the same behind: an environment, which is a folder with a `site-packages` in
//! it. So it doesn't matter who made one. Nothing in it runs while a program is compiled, not even
//! the code that packages have for the start of Python.

mod advice;
mod installed;
mod metadata;

pub use advice::explain;
pub use installed::Installed;
pub use metadata::answers;

use std::ffi::OsString;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::{env, fs};

/// Where the packages of a program are.
#[derive(Default)]
pub struct Environment {
    /// Its folder, such as `.venv`.
    pub root: PathBuf,
    /// The version of its Python, such as `3.15`, if anything says so.
    pub version: Option<String>,
    /// The folders where packages are installed.
    pub sites: Vec<PathBuf>,
    /// All folders where imports look, with those of projects that were installed as they are. They
    /// have the order of `sys.path`.
    pub folders: Vec<PathBuf>,
    /// Modules of such projects that have a place of their own. Python asks for them last.
    modules: Vec<(String, PathBuf)>,
}

/// The code of a module that a program gets instead of the one in its package. For this version of
/// Python, that one has nothing of its own, and it changes the inside of Python's `typing`.
pub fn own_text(module: &str) -> Option<&'static str> {
    (module == "typing_extensions").then_some(include_str!("packages/typing_extensions.py"))
}

/// The text of a file in a package. Old ones can have another encoding than UTF-8, and nobody
/// should have to change them for that.
pub fn text(bytes: Vec<u8>) -> io::Result<String> {
    const LATIN: [&str; 9] =
        ["latin-1", "latin1", "latin", "l1", "iso-8859-1", "iso8859-1", "iso-latin-1", "8859", "cp819"];
    let name = typhon_base::encoding(&bytes).map(|(name, _)| name.to_ascii_lowercase().replace('_', "-"));
    let is_utf8 = name.as_ref().is_none_or(|name| name.starts_with("utf-8") || name == "utf8") || bytes.is_ascii();
    if name.is_some_and(|name| LATIN.contains(&&name[..])) {
        // Each byte is the number of its character.
        return Ok(bytes.into_iter().map(char::from).collect());
    }
    String::from_utf8(bytes).ok().filter(|_| is_utf8).ok_or_else(|| ErrorKind::InvalidData.into())
}

impl Environment {
    /// Finds the environment for a program in this folder. The active one comes first, then the
    /// `.venv` of the project, and then the Python that the shell would start.
    pub fn find(folder: &Path) -> Option<Environment> {
        // An environment that was removed can still be active in a shell.
        let active = |name| variable(name).map(PathBuf::from).filter(|root| root.is_dir());
        // Many shells always have this one, whatever they are used for.
        let is_base = variable("CONDA_DEFAULT_ENV").is_some_and(|name| name == "base");
        let conda = |wanted: bool| active("CONDA_PREFIX").filter(|_| is_base == wanted);
        let root = active("VIRTUAL_ENV").or_else(|| conda(false)).or_else(|| of_project(folder));
        match root.or_else(|| conda(true)) {
            Some(root) => Some(Environment::new(root, None)),
            None => Environment::of_python(&python()?),
        }
    }

    /// What a Python has. On Windows, the program is right in its folder.
    fn of_python(python: &Path) -> Option<Environment> {
        let above = |path: &Path| path.parent()?.parent().map(Path::to_path_buf);
        let own = above(python).filter(|root| root.join("pyvenv.cfg").is_file());
        let (root, version) = own.map(|root| (root, None)).or_else(|| real(python))?;
        let found = Environment::new(root, version);
        (!found.sites.is_empty()).then_some(found)
    }

    fn new(root: PathBuf, version: Option<String>) -> Environment {
        let mut found = Environment { version, ..Environment::default() };
        let mut base = Some(root.clone());
        if let Ok(settings) = fs::read_to_string(root.join("pyvenv.cfg")) {
            let setting = |name: &str| {
                let all = settings.lines().rev().filter_map(|line| line.split_once('='));
                all.map(|(known, value)| (known.trim(), value.trim()))
                    .find(|(known, _)| known.eq_ignore_ascii_case(name))
            };
            let version = setting("version_info").or(setting("version"));
            found.version = version.and_then(|(_, version)| short_version(version));
            found.add_sites(&root);
            // It can also see what its Python has, unless it says something else.
            let sees_all = setting("include-system-site-packages");
            let sees_all = sees_all.is_none_or(|(_, value)| value.eq_ignore_ascii_case("true"));
            let home = setting("home").filter(|_| sees_all);
            base = home.and_then(|(_, home)| real(&in_folder(Path::new(home))?)).map(|(root, _)| root);
        }
        if let Some(base) = base {
            found.add_user_sites(&base);
            found.add_sites(&base);
        }
        found.root = root;
        found
    }

    /// Adds the folders with packages that are there.
    fn add_sites(&mut self, root: &Path) {
        let version = self.version.take().or_else(|| newest(&root.join("lib"))).unwrap_or_default();
        // The second one belongs to a Python without the global lock, the last ones to Debian.
        let places = [
            format!("lib/python{version}/site-packages"),
            format!("lib/python{version}t/site-packages"),
            format!("lib64/python{version}/site-packages"),
            "Lib/site-packages".into(),
            format!("local/lib/python{version}/dist-packages"),
            "lib/python3/dist-packages".into(),
        ];
        for place in places {
            self.add_site(root.join(place));
        }
        self.version = Some(version).filter(|version| !version.is_empty());
    }

    /// Adds the folder of packages that a user has installed without an environment.
    fn add_user_sites(&mut self, base: &Path) {
        if variable("PYTHONNOUSERSITE").is_some() {
            return;
        }
        let version = self.version.clone().or_else(|| newest(&base.join("lib"))).unwrap_or_default();
        let home = env::home_dir().unwrap_or_default();
        let (folder, place) = if cfg!(windows) {
            let folder = variable("APPDATA").map(|folder| Path::new(&folder).join("Python"));
            (folder.unwrap_or_default(), format!("Python{}/site-packages", version.replace('.', "")))
        } else if base.iter().any(|part| part == "Python.framework") {
            // The one of python.org or Homebrew.
            (home.join("Library/Python").join(version), "lib/python/site-packages".into())
        } else {
            (home.join(".local"), format!("lib/python{version}/site-packages"))
        };
        self.add_site(variable("PYTHONUSERBASE").map_or(folder, PathBuf::from).join(place));
    }

    /// Adds a folder with packages, and right after it those that its `.pth` files name.
    fn add_site(&mut self, site: PathBuf) {
        let real = |folder: &PathBuf| fs::canonicalize(folder).ok();
        // Two names can lead to the same folder.
        if !site.is_dir() || self.sites.iter().any(|known| real(known) == real(&site)) {
            return;
        }
        let names = fs::read_dir(&site).into_iter().flatten().flatten().map(|file| file.file_name());
        let mut names: Vec<String> = names.filter_map(|name| name.into_string().ok()).collect();
        names.retain(|name| !name.starts_with('.'));
        names.sort_unstable();
        self.folders.push(site.clone());
        for name in &names {
            let read = || fs::read_to_string(site.join(name)).unwrap_or_default();
            if name.ends_with(".pth") {
                self.read_pth(&site, &read());
            } else if name.ends_with(".start") {
                read().lines().for_each(|line| self.add_modules(&site, line.trim()));
            }
        }
        self.sites.push(site);
    }

    fn read_pth(&mut self, site: &Path, text: &str) {
        for line in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
            let Some(code) = line.strip_prefix("import ").or(line.strip_prefix("import\t")) else {
                let folder = site.join(line);
                if !line.is_empty() && !line.starts_with('#') && folder.is_dir() && !self.folders.contains(&folder) {
                    self.folders.push(folder);
                }
                continue;
            };
            self.add_modules(site, code);
        }
    }

    /// Adds the modules of a project that code for the start of Python is about. What setuptools
    /// and `editables` write there calls a file next to it, which says where they are. Any other
    /// such code has no effect here.
    fn add_modules(&mut self, site: &Path, code: &str) {
        let module = code.split([';', ',', ' ', ':']).next().unwrap_or_default();
        let finder = fs::read_to_string(site.join(module).with_extension("py")).unwrap_or_default();
        self.modules.extend(places_in(&finder));
    }

    /// Where a module of a project is that has a place of its own, without the ending of a file.
    pub fn own_place(&self, module: &str) -> Option<PathBuf> {
        let is_it = |(name, place): &(String, PathBuf)| (name == module).then(|| place.clone());
        // A package without an `__init__.py` isn't in the list, but what is in it.
        let around = |(name, place): &(String, PathBuf)| {
            let inner = name.strip_prefix(module)?.strip_prefix('.')?;
            let folder = place.ancestors().nth(inner.split('.').count())?;
            folder.ends_with(module.replace('.', "/")).then(|| folder.to_path_buf())
        };
        self.modules.iter().find_map(is_it).or_else(|| self.modules.iter().find_map(around))
    }

    /// The types of a module, if they have a file of their own. A package that only has types comes
    /// before the file next to the module.
    pub fn stub(&self, module: &str, file: &Path) -> Option<String> {
        let (first, rest) = module.split_once('.').unwrap_or((module, ""));
        let inner = rest.replace('.', "/");
        let own = |folder: &PathBuf| folder.join(format!("{first}-stubs")).join(&inner);
        let places = self.folders.iter().map(own);
        let files = places.flat_map(|place| [place.join("__init__.pyi"), place.with_extension("pyi")]);
        files.chain([file.with_extension("pyi")]).find_map(|file| fs::read_to_string(file).ok())
    }

    /// The folder with installed packages that a file is in.
    pub fn site_of(&self, file: &Path) -> Option<&PathBuf> {
        self.sites.iter().find(|site| file.starts_with(site))
    }
}

/// The modules and their places in a file that setuptools or `editables` made for a project.
fn places_in(finder: &str) -> Vec<(String, PathBuf)> {
    let dictionary = finder.split_once("\nMAPPING").and_then(|(_, rest)| rest.split_once('{')?.1.split_once('}'));
    let calls = || finder.lines().filter_map(|line| line.split_once(".map_module(").map(|(_, rest)| rest));
    let texts: Vec<String> = match dictionary {
        Some((pairs, _)) => quoted(pairs),
        None => calls().flat_map(quoted).collect(),
    };
    let pairs = texts.chunks_exact(2).map(|pair| (pair[0].clone(), without_ending(&pair[1])));
    pairs.collect()
}

/// `/a/b` for `/a/b.py` and for `/a/b/__init__.py`.
fn without_ending(file: &str) -> PathBuf {
    let path = Path::new(file);
    match path.parent() {
        Some(folder) if path.ends_with("__init__.py") => folder.to_path_buf(),
        _ => PathBuf::from(file.strip_suffix(".py").unwrap_or(file)),
    }
}

/// All texts between quotes in a piece of Python.
fn quoted(code: &str) -> Vec<String> {
    let mut all = vec![];
    let mut rest = code;
    while let Some(start) = rest.find(['"', '\'']) {
        let (quote, inner) = rest[start..].split_at(1);
        let Some((text, after)) = inner.split_once(quote) else { break };
        all.push(text.replace("\\\\", "\\"));
        rest = after;
    }
    all
}

/// The `.venv` in a folder or above it, or else above the current one.
fn of_project(folder: &Path) -> Option<PathBuf> {
    let here = env::current_dir().ok()?;
    let is_one = |folder: &Path| Some(folder.join(".venv")).filter(|root| root.join("pyvenv.cfg").is_file());
    let above = |start: PathBuf| start.ancestors().find_map(is_one);
    let root = above(here.join(folder)).or_else(|| above(here.clone()))?;
    // Messages have the short name.
    Some(root.strip_prefix(&here).map(Path::to_path_buf).unwrap_or(root))
}

/// A variable of the shell. An empty one is the same as none.
fn variable(name: &str) -> Option<OsString> {
    env::var_os(name).filter(|value| !value.is_empty())
}

/// The Python that the shell would start.
fn python() -> Option<PathBuf> {
    env::split_paths(&variable("PATH")?).find_map(|folder| in_folder(&folder))
}

/// The folder that a Python itself is in, and its version. Links lead there from everywhere.
fn real(python: &Path) -> Option<(PathBuf, Option<String>)> {
    let python = fs::canonicalize(python).ok()?;
    let folder = python.parent()?;
    let root = if cfg!(windows) { folder } else { folder.parent()? };
    let version = python.file_name()?.to_str()?.strip_prefix("python").and_then(short_version);
    Some((root.to_path_buf(), version))
}

fn in_folder(folder: &Path) -> Option<PathBuf> {
    ["python3", "python", "python.exe"].iter().map(|name| folder.join(name)).find(|file| file.is_file())
}

/// `3.15` for `3.15.3`, and also for `3.15t`, which has no global lock.
fn short_version(version: &str) -> Option<String> {
    let mut parts = version.trim_end_matches('t').split('.');
    let (major, minor) = (parts.next()?, parts.next()?);
    let is_number = |part: &str| part.parse::<u32>().is_ok();
    (is_number(major) && is_number(minor)).then(|| format!("{major}.{minor}"))
}

/// The newest version that has a folder like `python3.15` in this one.
fn newest(folder: &Path) -> Option<String> {
    let names = fs::read_dir(folder).ok()?.flatten().filter_map(|entry| entry.file_name().into_string().ok());
    let versions = names.filter_map(|name| short_version(name.strip_prefix("python")?));
    versions.max_by_key(|version| version.split('.').filter_map(|part| part.parse().ok()).collect::<Vec<u32>>())
}
