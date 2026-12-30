//! What a package leaves behind when it is installed: a folder like `click-8.5.1.dist-info`.

use super::Environment;
use std::fs;
use std::path::{Path, PathBuf};

/// An installed package.
pub struct Installed {
    pub name: String,
    pub version: String,
    /// The folder with everything about it. Old packages can have a single file instead.
    pub about: PathBuf,
}

impl Installed {
    /// All packages in some folders, in the order in which Python finds them.
    pub fn all<'a>(folders: impl IntoIterator<Item = &'a PathBuf>) -> Vec<Installed> {
        // The folder of a program that is started right there has no name.
        let named = |folder: &'a PathBuf| if folder.as_os_str().is_empty() { Path::new(".") } else { folder };
        let entries = |folder: &'a PathBuf| fs::read_dir(named(folder)).into_iter().flatten().flatten();
        folders.into_iter().flat_map(entries).filter_map(|entry| Installed::new(entry.path())).collect()
    }

    fn new(about: PathBuf) -> Option<Installed> {
        let folder = about.file_name()?.to_str()?;
        let whole = folder.strip_suffix(".dist-info").or(folder.strip_suffix(".egg-info"))?;
        let read = |file: &Path| fs::read(file).ok();
        let text = read(&about.join("METADATA")).or_else(|| read(&about.join("PKG-INFO"))).or_else(|| read(&about));
        // Something can be left of a package that was removed.
        let text = String::from_utf8_lossy(&text.unwrap_or_default()).into_owned();
        let field = |name: &str| {
            let head = text.lines().take_while(|line| !line.is_empty());
            head.filter_map(|line| line.split_once(": ")).find(|(known, _)| *known == name).map(|(_, value)| value)
        };
        let (name, version) = whole.split_once('-').unwrap_or((whole, ""));
        let [name, version] =
            [("Name", name), ("Version", version)].map(|(known, other)| field(known).unwrap_or(other).to_string());
        Some(Installed { name, version, about })
    }

    /// The package that a file in a `site-packages` belongs to.
    pub fn of_file(environment: &Environment, file: &Path) -> Option<Installed> {
        let own = file.strip_prefix(environment.site_of(file)?).ok()?;
        let first = own.iter().next()?.to_str()?;
        let mut all = Installed::all(&environment.folders);
        let has_it = |package: &Installed| package.files().iter().any(|known| Path::new(known) == own);
        // Some tools don't say which files belong to a package. Then the names have to be enough.
        let has_name = |package: &Installed| normal(&package.name) == normal(first.trim_end_matches(".py"));
        let at = all.iter().position(has_it).or_else(|| all.iter().position(has_name))?;
        Some(all.swap_remove(at))
    }

    /// `click` 8.5.1 in `.venv`, for a message. Packages for another Python can differ from those that
    /// this one would get.
    pub fn shown(&self, environment: &Environment) -> String {
        let folder = self.about.parent().unwrap_or(&self.about);
        // The rest of the path to a `site-packages` says nothing more.
        let folder = if folder.starts_with(&environment.root) { &environment.root } else { folder };
        let shown = format!("`{}` {} in `{}`", self.name, self.version, folder.display());
        match environment.version.as_deref() {
            None | Some("3.15") => shown,
            Some(version) => format!("{shown}, which is for Python {version}"),
        }
    }

    /// The files of the package, as its `RECORD` lists them. The tools before that had a list
    /// without anything but the names.
    pub fn files(&self) -> Vec<String> {
        let read = |name: &str| fs::read_to_string(self.about.join(name)).ok();
        let record = read("RECORD").or_else(|| read("SOURCES.txt")).unwrap_or_default();
        let path = |line: &str| match line.strip_prefix('"') {
            // A name with a `,` in it.
            Some(rest) => rest.split_once("\",").map_or("", |(path, _)| path).replace("\"\"", "\""),
            None => line.split(',').next().unwrap_or_default().to_string(),
        };
        record.lines().map(path).collect()
    }
}

/// How package indexes compare names: `My.Tool` is `my-tool`.
pub fn normal(name: &str) -> String {
    let mut all = String::new();
    for c in name.chars() {
        match c {
            '-' | '_' | '.' if all.ends_with('-') => {}
            '-' | '_' | '.' => all.push('-'),
            c => all.push(c.to_ascii_lowercase()),
        }
    }
    all
}
