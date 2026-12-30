//! Tests programs with packages, as uv and pip install them.
//!
//! A test is a project with its `main.py`. What is in its folder `installed` goes into the
//! `site-packages` of a real environment, with the path of the project instead of `{PROJECT}`. What
//! is in `user` was installed for the user, and then the environment sees that, too.

use super::*;
use typhon_base::Toml;

const SITE: &str = if cfg!(windows) { ".venv/Lib/site-packages" } else { ".venv/lib/python3.15/site-packages" };

/// A copy of a project with an environment of its own.
struct Project(Temporary);

impl Project {
    fn new(kind: &str, file: &Path) -> Project {
        let from = Path::new(ROOT).join(file.parent().expect("it is in a folder"));
        let root = Temporary::of(kind, file.parent().expect("it is in a folder"));
        std::fs::create_dir_all(&root.0).expect("the folder can be made");
        // The names in messages are the same whatever leads to the folder.
        let project = Project(Temporary(std::fs::canonicalize(&root.0).expect("it was just made")));
        std::mem::forget(root);
        copy_all(&from, project.folder());
        project
    }

    fn folder(&self) -> &Path {
        &self.0.0
    }

    /// Makes the `.venv` and installs everything into it.
    fn install(&self) {
        let made = run(python().args(["-m", "venv", "--without-pip"]).arg(self.folder().join(".venv")));
        assert_eq!(made.code, Some(0), "{}", made.err);
        let from = self.folder().join("installed");
        if from.is_dir() {
            copy_all(&from, &self.folder().join(SITE));
            self.fill_in(&self.folder().join(SITE));
            std::fs::remove_dir_all(from).expect("it is a copy");
        }
        let user = self.folder().join("user");
        if user.is_dir() {
            let settings = self.folder().join(".venv/pyvenv.cfg");
            let text = std::fs::read_to_string(&settings).expect("every environment has one");
            let text = text.replace("include-system-site-packages", "nothing");
            std::fs::write(settings, text).expect("the file can be written");
            let place = self.run(python().args(["-c", "import site; print(site.getusersitepackages())"]));
            copy_all(&user, Path::new(place.out.trim()));
        }
    }

    fn fill_in(&self, folder: &Path) {
        for entry in std::fs::read_dir(folder).expect("the folder exists") {
            let path = entry.expect("the entry is readable").path();
            if path.is_dir() {
                self.fill_in(&path);
            } else if let Ok(text) = std::fs::read_to_string(&path)
                && text.contains("{PROJECT}")
            {
                let project = self.folder().to_string_lossy();
                std::fs::write(&path, text.replace("{PROJECT}", &project)).expect("the file can be written");
            }
        }
    }

    /// Runs a program in the folder of the project. The packages of this computer don't matter, and
    /// an environment that was removed can still be active.
    fn run(&self, command: &mut Command) -> Outcome {
        command.env("PYTHONUSERBASE", self.folder().join("base")).env("VIRTUAL_ENV", self.folder().join("removed"));
        let result = command.current_dir(self.folder()).env_remove("PYTHONPATH").output();
        let result = result.expect("the program starts");
        let text = |bytes: Vec<u8>| String::from_utf8(bytes).expect("output is UTF-8").replace("\r\n", "\n");
        Outcome { out: text(result.stdout), err: text(result.stderr), code: result.status.code() }
    }
}

#[test]
fn programs_with_packages_match_python() {
    each(files("tests/packages/programs"), |file| {
        let project = Project::new("project", file);
        project.install();
        let python = if cfg!(windows) { ".venv/Scripts/python.exe" } else { ".venv/bin/python" };
        let theirs = project.run(Command::new(project.folder().join(python)).args(["-B", "main.py"]));
        assert_eq!(theirs.code, Some(0), "{}: {}", file.display(), theirs.err);
        let ours = project.run(typhon().args(["run", "main.py"]));
        assert_eq!((&ours.out, ours.code), (&theirs.out, theirs.code), "{}: {}", file.display(), ours.err);
        let checked = project.run(typhon().args(["check", "main.py"]));
        assert_eq!(checked.code, Some(0), "{}: {}", file.display(), checked.err);
        let built = project.run(typhon().args(["build", "main.py", "-o", "program"]));
        assert_eq!(built.code, Some(0), "{}: {}", file.display(), built.err);
        // The program doesn't need them any more.
        std::fs::remove_dir_all(project.folder().join(".venv")).expect("it is there");
        let ours = project.run(&mut Command::new(project.folder().join("program")));
        assert_eq!((&ours.out, ours.code), (&theirs.out, theirs.code), "{}: {}", file.display(), ours.err);
    });
}

/// Only the files of the user get types, although the others need some, too.
#[test]
fn installed_packages_stay_as_they_are() {
    let project = Project::new("untyped", Path::new("tests/packages/programs/package_without_types/main.py"));
    project.install();
    let (main, package) = (project.folder().join("main.py"), project.folder().join(SITE).join("plain/__init__.py"));
    let read = |path: &Path| std::fs::read_to_string(path).expect("the file is there");
    let (typed, before) = (read(&main), read(&package));
    std::fs::write(&main, typed.replace("count: int, name: str", "count, name")).expect("the file can be written");
    let look = project.run(typhon().args(["check", "."]));
    assert_eq!((look.code, look.err.matches("error[").count()), (Some(2), 2), "{}", look.err);
    let fixed = project.run(typhon().args(["check", "--fix", "main.py"]));
    assert_eq!((read(&main), read(&package)), (typed, before), "{}{}", fixed.out, fixed.err);
    assert!(!fixed.out.contains("plain"), "{}", fixed.out);
    for args in [&["check", "."][..], &["check", "--json", "main.py"]] {
        let look = project.run(typhon().args(args));
        assert_eq!(look.code, Some(0), "{args:?}: {}{}", look.out, look.err);
    }
    // The package has to be proven like the rest, but nobody misses its types.
    let strict = project.run(typhon().args(["check", "--strict", "main.py"]));
    assert_eq!((strict.code, strict.err.matches("E0204").count()), (Some(2), 0), "{}", strict.err);
    assert!(strict.err.contains("this is in the package `plain` 1.0"), "{}", strict.err);
}

#[test]
fn problems_with_packages_say_what_to_do() {
    each(files("tests/packages/errors"), |file| {
        let project = Project::new("project", file);
        // Some projects have no environment yet.
        if project.folder().join("installed").exists() {
            project.install();
        }
        let mut command = typhon();
        let conda = project.folder().join("conda");
        if conda.is_dir() {
            command.env("CONDA_PREFIX", conda);
        }
        let ours = project.run(command.args(["check", "main.py"]));
        assert_eq!(ours.code, Some(2), "{}: {}", file.display(), ours.err);
        matches_file(file, &ours.err.replace(&*project.folder().to_string_lossy(), "{PROJECT}"));
    });
}

/// A link can lead to itself. Then there is no such module, and nothing else happens.
#[test]
#[cfg(unix)]
fn a_link_to_itself_is_no_module() {
    let folder = Temporary::new("links");
    std::fs::create_dir_all(&folder.0).expect("the folder can be made");
    std::os::unix::fs::symlink("looped.py", folder.0.join("looped.py")).expect("the link can be made");
    let main = folder.0.join("main.py");
    let program = "try:\n    import looped\nexcept ImportError as error:\n    print(error)\n";
    std::fs::write(&main, program).expect("the file can be written");
    let theirs = run(python().arg("-B").arg(&main));
    let ours = run_typhon("run", &main);
    assert_eq!((ours.out, ours.code), (theirs.out, theirs.code), "{}", ours.err);
}

/// The library lists the names that only Python has. Without that, an import with an `except
/// ImportError` would do as if they weren't there.
#[test]
#[cfg(target_os = "macos")]
fn every_name_of_the_library_is_known() {
    use typhon_base::Source;

    let source = Source::new("main.py", String::new());
    let modules = source.files().iter().enumerate().filter(|(file, _)| Source::is_library(*file));
    let modules = modules.map(|(_, file)| &file.module).filter(|module| !module.starts_with("builtins"));
    let lines = run(python().arg("tests/support/names.py").args(modules));
    assert_eq!(lines.code, Some(0), "{}", lines.err);
    let file = Temporary::new("names.py");
    file.write(&lines.out);
    let result = run_typhon("check", &file.0);
    let is_unknown = |line: &&str| line.contains("has no") || line.contains("there is no");
    let unknown: Vec<&str> = result.err.lines().filter(is_unknown).collect();
    assert!(unknown.is_empty(), "{unknown:#?}");
}

fn shown(value: &Toml) -> String {
    match value {
        Toml::Table(all) => {
            let entry =
                |(name, value): &(String, Toml)| format!("{}={} ", shown(&Toml::Text(name.clone())), shown(value));
            format!("{{{}}}", all.iter().map(entry).collect::<String>())
        }
        Toml::List(items) => format!("[{}]", items.iter().map(|item| shown(item) + " ").collect::<String>()),
        Toml::Text(text) => format!("'{}'", Vec::from_iter(text.chars().map(|c| format!("{:x}", c as u32))).join(".")),
        Toml::Bool(true) => "True".into(),
        Toml::Bool(false) => "False".into(),
        Toml::Other(_) => "other".into(),
    }
}

#[test]
fn toml_is_read_like_python_does() {
    let all = run(python().arg("tests/support/toml.py"));
    assert_eq!(all.code, Some(0), "{}", all.err);
    let mut others = vec![];
    for (document, wanted) in all.out.lines().filter_map(|line| line.split_once(' ')) {
        let byte = |at: usize| u8::from_str_radix(&document[at..at + 2], 16).expect("it is a byte");
        let text = String::from_utf8((0..document.len()).step_by(2).map(byte).collect()).expect("it is a text");
        let answer = Toml::read(&text).map_or("wrong".into(), |file| shown(&file));
        if answer != wanted {
            others.push((text.chars().take(80).collect::<String>(), answer, wanted));
        }
    }
    assert!(others.is_empty(), "{others:#?}");
}
