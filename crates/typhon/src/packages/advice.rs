//! What to say when a package is missing, or when the problem is in one.

use super::installed::normal;
use super::{Environment, Installed};
use crate::modules;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use typhon_base::{Diagnostic, Source, Span, Toml};

/// Well-known packages that aren't called like their module.
const NAMES: &[(&str, &str)] = &[
    ("Crypto", "pycryptodome"),
    ("OpenSSL", "pyOpenSSL"),
    ("PIL", "pillow"),
    ("attr", "attrs"),
    ("bs4", "beautifulsoup4"),
    ("cv2", "opencv-python"),
    ("dateutil", "python-dateutil"),
    ("docx", "python-docx"),
    ("dotenv", "python-dotenv"),
    ("fitz", "PyMuPDF"),
    ("git", "GitPython"),
    ("jwt", "PyJWT"),
    ("magic", "python-magic"),
    ("markdown_it", "markdown-it-py"),
    ("more_itertools", "more-itertools"),
    ("multipart", "python-multipart"),
    ("pkg_resources", "setuptools"),
    ("serial", "pyserial"),
    ("skimage", "scikit-image"),
    ("sklearn", "scikit-learn"),
    ("typing_extensions", "typing-extensions"),
    ("usb", "pyusb"),
    ("yaml", "PyYAML"),
    ("zmq", "pyzmq"),
];

/// Nobody goes through all problems of a package that others wrote.
const MOST_IN_A_PACKAGE: usize = 3;

/// Adds what the packages have to do with these problems.
pub fn explain(source: &Source, problems: Vec<Diagnostic>) -> Vec<Diagnostic> {
    let folder = Path::new(source.path()).parent().unwrap_or(Path::new(""));
    // Looking around in the folders is only worth it for a message.
    let environment = std::cell::LazyCell::new(|| Environment::find(folder).unwrap_or_default());
    let mut explained: Vec<Diagnostic> = vec![];
    // How many problems each package has, and where the last of them is that a message shows.
    let mut counts: HashMap<PathBuf, (usize, usize)> = HashMap::new();
    let mut packages: HashMap<&str, Option<Installed>> = HashMap::new();
    for problem in problems {
        let file = &source.files()[source.file_of(problem.main.span.lo)];
        // `__import__` has it as a text.
        let module = source.snippet(problem.main.span).trim_matches(['"', '\'']);
        let is_compiled = source.compiled(module).is_some();
        let problem = match problem.code {
            "E0305" => missing(source, &environment, module, problem),
            _ if is_compiled => compiled(source, &environment, module, problem),
            _ => problem,
        };
        let find = || Installed::of_file(&environment, Path::new(&file.path)).filter(|_| file.is_installed);
        let Some(package) = packages.entry(&file.path).or_insert_with(find) else {
            explained.push(problem);
            continue;
        };
        let (count, last) = counts.entry(package.about.clone()).or_default();
        *count += 1;
        if *count > MOST_IN_A_PACKAGE {
            continue;
        }
        *last = explained.len();
        let problem = match import_of(source, &file.module) {
            Some(import) => problem.also(import, "the program imports it here"),
            None => problem,
        };
        let is_said = problem.notes.iter().any(|note| note.contains(&package.shown(&environment)));
        let place = (!is_said).then(|| format!("this is in the package {}", package.shown(&environment)));
        let problem = place.into_iter().fold(problem, Diagnostic::note);
        // Nobody should change what a tool has installed.
        let help = "Typhon only reads the parts of a package that a program reaches, so the rest of it may work, and so may another version";
        let is_helped = problem.code == "E0305" || is_compiled;
        explained.push(if is_helped { problem } else { problem.help(help) });
    }
    for (count, last) in counts.into_values() {
        match count.saturating_sub(MOST_IN_A_PACKAGE) {
            0 => {}
            1 => explained[last].notes.push("there is 1 more problem in this package".into()),
            more => explained[last].notes.push(format!("there are {more} more problems in this package")),
        }
    }
    explained
}

/// Where the program itself imports a module or its package.
fn import_of(source: &Source, module: &str) -> Option<Span> {
    let first = module.split('.').next()?;
    let mut own =
        (0..source.files().len()).filter(|&file| !Source::is_library(file) && !source.files()[file].is_installed);
    own.find_map(|file| {
        let imports = typhon_syntax::modules(source, file);
        let (word, _) = imports.into_iter().find(|(_, name)| name.split('.').next() == Some(first))?;
        let line = source.padded()[word.lo as usize..].split(['\n', ';', '#']).next()?;
        Some(Span::new(word.lo, word.lo + line.trim_end().len() as u32))
    })
}

fn compiled(source: &Source, environment: &Environment, module: &str, problem: Diagnostic) -> Diagnostic {
    let file = Path::new(source.compiled(module).unwrap_or_default());
    let help = "a program with it needs Python itself, or another package that has only Python code";
    match Installed::of_file(environment, file) {
        Some(package) => problem.note(format!("it is in the package {}", package.shown(environment))).help(help),
        None => problem.note(format!("it is in `{}`", file.display())).help(help),
    }
}

fn missing(source: &Source, environment: &Environment, module: &str, problem: Diagnostic) -> Diagnostic {
    if let Some(folder) = modules::above(source.path(), module) {
        let folder = folder.display();
        return problem.help(format!("it is in `{folder}`, where Python and Typhon look if `PYTHONPATH` has that"));
    }
    let first = module.split('.').next().unwrap_or(module);
    if typhon_base::is_of_other_system(first) {
        return problem;
    }
    // After a dot, the module belongs to the package that this file is in.
    let start = problem.main.span.lo as usize;
    let around = source.padded()[..start].ends_with('.').then(|| source.file_of(start as u32));
    if let Some(file) = around.or_else(|| source.module(first)) {
        let mut problem = problem;
        if let Some(package) = Installed::of_file(environment, Path::new(&source.files()[file].path)) {
            problem.notes.push(format!("the package {} doesn't have it", package.shown(environment)));
            problem.help = None;
        }
        return problem;
    }
    let known = NAMES.iter().find(|(known, _)| *known == first).map(|(_, package)| *package);
    let project = Project::of(source, environment);
    let package = project.listed(known.unwrap_or(first)).unwrap_or(known.unwrap_or(first));
    let (steps, is_listed) = project.steps(package, environment);
    let is_sure = known.is_some() || is_listed;
    let problem = match &environment.version {
        Some(version) if environment.root.join("pyvenv.cfg").is_file() => {
            let place = format!("`{}` for Python {version}", environment.root.display());
            problem.note(match Installed::all(&environment.folders).len() {
                0 => format!("there are no packages in {place}"),
                1 => format!("the only package in {place} doesn't have it"),
                count => format!("none of the {count} packages in {place} has it"),
            })
        }
        _ => problem,
    };
    if is_sure {
        return problem.help(steps);
    }
    problem.help(format!("this needs the file `{first}.py` next to the program, or if it is a package: {steps}"))
}

/// How a project installs its packages.
struct Project {
    tool: Tool,
    /// The packages that it lists, and the file that does.
    listed: Vec<String>,
    list: String,
    /// The program, for a command that runs it.
    program: String,
}

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    /// The program lists its packages itself, in a comment at its start.
    Script,
    Uv,
    Poetry,
    Pdm,
    Pipenv,
    Hatch,
    Conda,
    /// The environment comes from uv, but there is no project.
    UvPip,
    Pip,
}

impl Project {
    fn of(source: &Source, environment: &Environment) -> Project {
        let program = source.path().to_string();
        if let Some(listed) = script(source.text_of(Source::MAIN)) {
            return Project { tool: Tool::Script, listed, list: program.clone(), program };
        }
        let folder = fs::canonicalize(&program).ok().and_then(|file| file.parent().map(Path::to_path_buf));
        const LISTS: [&str; 5] =
            ["pyproject.toml", "requirements.txt", "Pipfile", "environment.yml", "environment.yaml"];
        let is_root = |folder: &&Path| LISTS.iter().any(|name| folder.join(name).is_file());
        let root = folder.iter().flat_map(|folder| folder.ancestors()).find(is_root).map(Path::to_path_buf);
        let has = |name: &str| root.as_ref().is_some_and(|root| root.join(name).is_file());
        let read = |name: &str| fs::read_to_string(root.as_ref()?.join(name)).ok();
        let settings = read("pyproject.toml").and_then(|text| Toml::read(&text).ok());
        let sets = |names: &[&str]| settings.as_ref().is_some_and(|settings| settings.get(names).is_some());
        let made_by_uv =
            fs::read_to_string(environment.root.join("pyvenv.cfg")).is_ok_and(|text| text.contains("\nuv ="));
        let tool = if has("uv.lock") || sets(&["tool", "uv"]) {
            Tool::Uv
        } else if has("poetry.lock") || sets(&["tool", "poetry"]) {
            Tool::Poetry
        } else if has("pdm.lock") || sets(&["tool", "pdm"]) {
            Tool::Pdm
        } else if has("Pipfile") {
            Tool::Pipenv
        } else if sets(&["tool", "hatch", "envs"]) {
            Tool::Hatch
        } else if environment.root.join("conda-meta").is_dir() {
            Tool::Conda
        } else if made_by_uv {
            if sets(&["project"]) { Tool::Uv } else { Tool::UvPip }
        } else {
            Tool::Pip
        };
        let list = LISTS.into_iter().find(|&name| has(name)).unwrap_or("requirements.txt");
        let listed = match (&settings, read(list)) {
            (Some(settings), _) if list == "pyproject.toml" => listed_in(settings),
            // The other lists have a name at the start of a line, at most after a `-`.
            (_, Some(text)) => text.lines().map(|line| name_of(line.trim_start_matches([' ', '-', '"']))).collect(),
            _ => vec![],
        };
        Project { tool, listed, list: list.into(), program }
    }

    /// A package by the name that the project has for it.
    fn listed(&self, package: &str) -> Option<&str> {
        self.listed.iter().find(|known| normal(known) == normal(package)).map(String::as_str)
    }

    /// What installs a package, and whether the project knows it already.
    fn steps(&self, package: &str, environment: &Environment) -> (String, bool) {
        let is_listed = self.listed(package).is_some();
        let (list, program) = (&self.list, &self.program);
        let is_active = std::env::var_os("VIRTUAL_ENV").is_some_and(|root| environment.root == Path::new(&root))
            || environment.root.join("conda-meta").is_dir();
        // These tools keep the environment somewhere else, and only they know where.
        let through = |tool: &str| match is_active || environment.root.ends_with(".venv") {
            true => String::new(),
            false => format!(", and `{tool} run typhon run {program}` finds it"),
        };
        let pip = |what: &str| match () {
            () if is_active => format!("`pip install {what}` installs it"),
            () if environment.root.join("pyvenv.cfg").is_file() => {
                format!("`{} -m pip install {what}` installs it", python_in(&environment.root).display())
            }
            // Without an environment, nobody has chosen a tool yet.
            () => format!("`uv venv` and `uv pip install {what}` install it"),
        };
        let steps = match (self.tool, is_listed) {
            (Tool::Script, true) => {
                let uv = format!("uv run --with-requirements {program} typhon run {program}");
                format!(
                    "the program lists it at its start, and `{uv}` installs it, as `uv run {program}` does for Python"
                )
            }
            (Tool::Script, false) => {
                format!("`uv add --script {program} {package}` adds it to those at the start of the program")
            }
            (Tool::Uv, true) => format!("`{list}` lists it, and `uv sync` installs it"),
            (Tool::Uv, false) => format!("`uv add {package}` installs it"),
            (Tool::Poetry, true) => format!("`{list}` lists it, and `poetry install` installs it{}", through("poetry")),
            (Tool::Poetry, false) => format!("`poetry add {package}` installs it{}", through("poetry")),
            (Tool::Pdm, true) => format!("`{list}` lists it, and `pdm install` installs it"),
            (Tool::Pdm, false) => format!("`pdm add {package}` installs it"),
            (Tool::Pipenv, true) => format!("`{list}` lists it, and `pipenv install` installs it{}", through("pipenv")),
            (Tool::Pipenv, false) => format!("`pipenv install {package}` installs it{}", through("pipenv")),
            (Tool::Hatch, true) => format!("`{list}` lists it, and `hatch run typhon run {program}` installs it first"),
            (Tool::Hatch, false) => {
                format!(
                    "add `{package}` to the `dependencies` in `{list}`, and `hatch run typhon run {program}` installs it"
                )
            }
            (Tool::Conda, true) if list.starts_with("environment") => {
                format!("`{list}` lists it, and `conda env update --file {list}` installs it")
            }
            (Tool::Conda, _) => format!("`conda install {package}` installs it"),
            (Tool::UvPip, true) => format!("`{list}` lists it, and `uv pip install -r {list}` installs it"),
            (Tool::UvPip, false) => format!("`uv pip install {package}` installs it"),
            (Tool::Pip, true) if list == "pyproject.toml" => format!("`{list}` lists it, and {}", pip("-e .")),
            (Tool::Pip, true) => format!("`{list}` lists it, and {}", pip(&format!("-r {list}"))),
            (Tool::Pip, false) => pip(package),
        };
        (steps, is_listed)
    }
}

fn python_in(environment: &Path) -> PathBuf {
    environment.join(if cfg!(windows) { "Scripts\\python" } else { "bin/python" })
}

/// All packages that a `pyproject.toml` lists.
fn listed_in(settings: &Toml) -> Vec<String> {
    let lists = |names: &[&str]| settings.get(names).map_or(&[][..], Toml::entries).iter();
    let own = settings.get(&["project", "dependencies"]).into_iter();
    let groups = lists(&["project", "optional-dependencies"]).chain(lists(&["dependency-groups"]));
    let lines = own.chain(groups.map(|(_, list)| list)).flat_map(Toml::items).filter_map(Toml::text).map(name_of);
    // Poetry has tables of its own.
    let more = lists(&["tool", "poetry", "group"]).filter_map(|(_, group)| group.get(&["dependencies"]));
    let tables = settings.get(&["tool", "poetry", "dependencies"]).into_iter().chain(more);
    lines.chain(tables.flat_map(Toml::entries).map(|(name, _)| name.clone())).collect()
}

/// `requests` for `requests[socks]>=2.32; python_version > "3.9"`.
fn name_of(requirement: &str) -> String {
    let is_part = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
    requirement.trim_start().split(|c| !is_part(c)).next().unwrap_or_default().to_string()
}

/// The packages in the block `# /// script` at the start of a program, if it has one.
fn script(text: &str) -> Option<Vec<String>> {
    let mut lines = text.lines().skip_while(|line| line.trim_end() != "# /// script").skip(1);
    let mut block = String::new();
    loop {
        let line = lines.next()?;
        if line.trim_end() == "# ///" {
            break;
        }
        block += line.strip_prefix('#')?;
        block.push('\n');
    }
    // Each line has a space after the `#`, which TOML ignores at the start of a line.
    let settings = Toml::read(&block).ok()?;
    let all = settings.get(&["dependencies"]).map_or(&[][..], Toml::items);
    Some(all.iter().filter_map(Toml::text).map(name_of).collect())
}
