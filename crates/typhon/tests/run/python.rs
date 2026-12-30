//! Tests what Python gets from `typhon build`: compiled modules, and files for package managers.

use super::*;

/// Compiles all modules of a test, and leaves out the program that uses them.
fn compile(folder: &Path, output: &Path) {
    let args = ["--extension", "--except", "main", "-o"];
    let built = run(typhon().arg("build").args(args).arg(output).arg(folder));
    assert_eq!(built.code, Some(0), "{}: {}", folder.display(), built.err);
}

/// Everything in an error output except for lines of the source, which only Python has here.
fn without_code(err: &str, folder: &Path) -> Vec<String> {
    let folder = format!("{}/", std::fs::canonicalize(folder).expect("it exists").display());
    err.lines().filter(|line| !line.starts_with("    ")).map(|line| line.replace(&folder, "")).collect()
}

#[test]
fn modules_match_python() {
    each(files("tests/python/modules"), |file| {
        let folder = &Path::new(ROOT).join(file.parent().expect("it is in a folder"));
        let output = &Temporary::of("modules", file.parent().expect("it is in a folder")).0;
        compile(folder, output);
        let copy = output.join("main.py");
        copy_all(&folder.join("main.py"), &copy);
        let ours = run_python(&copy);
        if folder.join("main.txt").is_file() {
            assert_eq!(ours.code, Some(0), "{}", ours.err);
            return matches_file(file, &ours.out);
        }
        let theirs = run_python(&folder.join("main.py"));
        assert_eq!((&ours.out, ours.code), (&theirs.out, theirs.code), "{}\n{}", file.display(), ours.err);
        assert_eq!(without_code(&ours.err, output), without_code(&theirs.err, folder), "{}", file.display());
    });
}

#[test]
fn modules_say_what_python_cannot_use() {
    each(files("tests/python/errors"), |file| {
        let result = run(typhon().args(["build", "--extension"]).arg(file));
        assert_eq!(result.code, Some(2), "{}", file.display());
        matches_file(file, &result.err);
    });
}

#[test]
fn modules_that_cannot_be_made_say_why() {
    let folder = &Temporary::new("unmade").0;
    let file = |name: &str, code: &str| {
        let path = folder.join(name);
        std::fs::create_dir_all(path.parent().expect("it is in the folder")).expect("it can be made");
        std::fs::write(path, code).expect("it fits");
    };
    file("used.py", "SIZE = 1\n");
    file("uses.py", "import used\n");
    file("letters/größe.py", "SIZE = 1\n");
    file("nothing/README", "");
    file("nothing/tests/test.py", "");
    let build = |path: &str, more: &[&str]| {
        let result = run(typhon().args(["build", "--extension"]).arg(folder.join(path)).args(more));
        assert_eq!((result.code, result.out.as_str()), (Some(2), ""));
        let first = result.err.lines().next().expect("it says something");
        first.replace(&format!("{}/", folder.display()), "")
    };
    let nothing = "error: there is nothing to compile in";
    assert!(build("absent.py", &[]).starts_with("error: can't read `absent.py`: "));
    assert_eq!(build("letters", &[]), "error: a compiled module needs a name of ASCII letters, and this is `größe`");
    // A folder without `__init__.py` is no part of what is around it.
    assert_eq!(build("nothing", &[]), format!("{nothing} `nothing`"));
    assert_eq!(build("nothing/README", &[]), format!("{nothing} `nothing/README`"));
    assert_eq!(build("uses.py", &[]), "error[E0902]: compiled modules need `used`, which stays as it is");
    let output = folder.join("uses.py/below");
    let problem = build("used.py", &["-o", &output.to_string_lossy()]);
    assert!(problem.starts_with("error: can't make `uses.py/below`: "), "{problem}");
}

/// Packs a project, and returns what was made in the order that Typhon says it.
fn pack(kind: &str, project: &str, output: &Path) -> Vec<PathBuf> {
    let project = format!("tests/python/projects/{project}");
    let built = run(typhon().args(["build", kind, &project, "-o"]).arg(output));
    assert_eq!(built.code, Some(0), "{project}: {}", built.err);
    built.out.lines().map(PathBuf::from).collect()
}

fn shown(file: &Path) -> String {
    let shown = run(python().arg("tests/support/wheels.py").arg(file));
    assert_eq!(shown.code, Some(0), "{}", shown.err);
    shown.out
}

#[test]
fn projects_become_archives() {
    for project in ["library", "tool"] {
        let output = Temporary::new(&format!("{project}-dist"));
        let kinds = ["--wheel", "--sdist"];
        let made: Vec<PathBuf> = kinds.iter().flat_map(|kind| pack(kind, project, &output.0)).collect();
        assert_eq!(made.len(), 3);
        let text: String = made.iter().map(|file| shown(file)).collect();
        matches_file(&Path::new("tests/python/projects").join(project).join("archives"), &text);
        // Nothing in them depends on when or where they were made.
        let again = Temporary::new(&format!("{project}-again"));
        for file in kinds.iter().flat_map(|kind| pack(kind, project, &again.0)) {
            let first = output.0.join(file.file_name().expect("it has a name"));
            assert!(std::fs::read(&file).expect("it was made") == std::fs::read(first).expect("so was this"));
        }
    }
}

/// Unpacks a wheel like an installer, and returns the folder.
fn install(wheel: &Path, name: &str) -> Temporary {
    let folder = Temporary::new(name);
    let done = run(python().arg("tests/support/wheels.py").arg(wheel).arg(&folder.0));
    assert_eq!(done.code, Some(0), "{}", done.err);
    folder
}

#[test]
fn wheels_work_without_typhon() {
    let output = Temporary::new("installed-dist");
    const USE: &str = "import my_kit, my_kit.words as words; print(my_kit.double(4), words.count('a b'), \
                       my_kit.numbers.__spec__.origin.rpartition('.')[2])
try: my_kit.numbers.fail()
except ValueError as error: print(error, error.__traceback__.tb_next.tb_lineno)";
    for (wheel, ending) in pack("--wheel", "library", &output.0).iter().zip(["py", "so"]) {
        let folder = install(wheel, "installed");
        let used = run(python().args(["-c", USE]).env("PYTHONPATH", &folder.0));
        assert_eq!((used.out, used.err), (format!("9 2 {ending}\non purpose 11\n"), String::new()));
    }
    let wheels = pack("--wheel", "tool", &output.0);
    let folder = install(&wheels[1], "installed-tool");
    let used = run(Command::new(folder.0.join("bin/say-it")).args(["a", "b"]));
    assert_eq!((used.out.as_str(), used.code), ("arguments: a b\n", Some(2)));
}

#[test]
fn projects_with_problems_are_no_wheels() {
    let project = Temporary::new("broken");
    let folder = &project.0;
    std::fs::create_dir_all(folder).expect("it can be made");
    std::fs::write(folder.join("pyproject.toml"), "[project]\nname = \"broken\"\nversion = \"1\"\n").expect("it fits");
    let build = |code: &str| {
        std::fs::write(folder.join("broken.py"), code).expect("it fits");
        run(typhon().args(["build", "--wheel"]).arg(folder))
    };
    let result = build("def size(text: str) -> int:\n    return text\n");
    assert_eq!((result.code, result.out.as_str()), (Some(2), ""));
    assert!(result.err.starts_with("error[E0201]"), "{}", result.err);
    let result = build("def size(text: str) -> int:\n    return len(text)\n");
    assert_eq!((result.code, result.out.lines().count()), (Some(0), 2), "{}", result.err);
    assert_eq!(std::fs::read_dir(folder.join("dist")).expect("it is where they go").count(), 2);
}

/// What `pip` and `uv` do with a project that has `typhon_build` as its backend.
#[test]
fn installers_can_build_projects() {
    const HOOKS: &str = "import sys, typhon_build as backend
print(backend.build_wheel(sys.argv[1]), backend.build_editable(sys.argv[1]), backend.build_sdist(sys.argv[1]))";
    let output = Temporary::new("hooks");
    std::fs::create_dir_all(&output.0).expect("it can be made");
    let program = Path::new(env!("CARGO_BIN_EXE_typhon")).parent().expect("it is in a folder");
    let path = format!("{}:{}", program.display(), std::env::var("PATH").expect("there is one"));
    let build = |project: &str| {
        let mut command = python();
        command.args(["-c", HOOKS]).arg(&output.0).env("PATH", &path).env("TYPHON_CACHE_DIR", "/dev/null");
        command.env("PYTHONPATH", Path::new(ROOT).join("scripts"));
        let result = command.current_dir(Path::new(ROOT).join(project)).output().expect("it starts");
        (String::from_utf8(result.stdout).expect("it is text"), result.status.code())
    };
    let (names, code) = build("tests/python/projects/tool");
    let names: Vec<&str> = names.split_whitespace().collect();
    let [wheel, editable, source] = names[..] else { panic!("there are three: {names:?} {code:?}") };
    assert!(wheel.starts_with("tool-2-py3-none-m") && wheel.ends_with(".whl"), "{wheel}");
    assert_eq!((editable, source), ("tool-2-py3-none-any.whl", "tool-2.tar.gz"));
    assert_eq!(std::fs::read_dir(&output.0).expect("it exists").count(), 3);
    let folder = install(&output.0.join(editable), "editable");
    let link = std::fs::read_to_string(folder.0.join("_tool-2.pth")).expect("it says where the project is");
    assert!(Path::new(link.trim_end()).join("tool.py").is_file());
    assert_eq!(build("tests/python"), (String::new(), Some(1)));
}

/// The writer of wheels is a program for both.
#[test]
fn wheels_follow_the_rules() {
    let file = Path::new("tests/python/wheel_rules.py");
    let folder = Path::new(ROOT).join("crates/typhon/src");
    for command in [&mut python(), typhon().arg("run")] {
        let result = run(command.arg(file).env("PYTHONPATH", &folder));
        assert_eq!(result.code, Some(0), "{}", result.err);
    }
}

#[test]
fn releases_fit_package_managers() {
    let result = run(python().arg("tests/python/package_rules.py"));
    assert_eq!(result.code, Some(0), "{}", result.err);
}
