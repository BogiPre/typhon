//! `scripts/install.ps1` on Windows. Programs of the system stand for those of a release.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;

use crate::{Place, ROOT, target};

/// A program of the system. `curl.exe` knows `--version`, like Typhon.
fn system(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").expect("Windows sets it")).join("System32").join(name)
}

impl Place {
    /// Where the script installs the program by default.
    fn typhon(&self) -> PathBuf {
        self.folder.join("home").join(".local").join("bin").join("typhon.exe")
    }

    /// Runs commands that have the script in `$script`. Returns their status and their output.
    fn shell(&self, commands: &str, variables: &[(&str, &str)]) -> (Option<i32>, String) {
        let mut shell = Command::new("powershell");
        let script = format!("$script = Get-Content -Raw '{ROOT}/scripts/install.ps1'; {commands}");
        shell.args(["-NoProfile", "-NonInteractive", "-Command", &script]).current_dir(&self.folder);
        shell.env("USERPROFILE", self.folder.join("home")).env("TYPHON_RELEASES", &self.address);
        for name in ["TYPHON_VERSION", "TYPHON_INSTALL_DIR"] {
            shell.env_remove(name);
        }
        let result = shell.envs(variables.iter().copied()).output().expect("it starts");
        (result.status.code(), String::from_utf8_lossy(&[result.stdout, result.stderr].concat()).into_owned())
    }

    /// Runs the script like `irm … | iex` does.
    fn run(&self, variables: &[(&str, &str)]) -> (Option<i32>, String) {
        self.shell("Invoke-Expression $script; exit $LASTEXITCODE", variables)
    }

    fn installs(&self, variables: &[(&str, &str)]) -> String {
        let (code, text) = self.run(variables);
        assert_eq!(code, Some(0), "{text}");
        assert_eq!(self.files(), [self.typhon()], "{text}");
        text
    }

    /// Expects a failure that leaves everything as it was.
    fn refuses(&self, variables: &[(&str, &str)], reason: &str) {
        let before = (self.files(), fs::read(self.typhon()).ok());
        let (code, text) = self.run(variables);
        assert_eq!(code, Some(1), "{text}");
        assert!(text.contains("error: ") && text.contains(reason), "{text}");
        assert!(before == (self.files(), fs::read(self.typhon()).ok()), "{text}");
    }
}

#[test]
fn installs_the_program() {
    let place = Place::new("fresh");
    place.publish_file(env!("CARGO_BIN_EXE_typhon").as_ref(), &target());
    let text = place.installs(&[]);
    assert!(text.contains(r"home\.local\bin;' + "), "{text}");
    assert!(text.ends_with("typhon run hello.py\r\n"), "{text}");
    let version = Command::new(place.typhon()).arg("--version").output().expect("it starts");
    assert_eq!(version.stdout, concat!("typhon ", env!("CARGO_PKG_VERSION"), "\n").as_bytes());

    // The folder for temporary files can have a short name, and the script names the whole one.
    let installed = text.lines().find_map(|line| line.strip_prefix("Installed "));
    let folder = installed.and_then(|path| path.strip_suffix(r"\typhon.exe")).expect("it says where");
    let path = |start: &str| format!("{start}{folder};{}", std::env::var("PATH").expect("there is one"));
    let text = place.installs(&[("PATH", &path(""))]);
    assert!(!text.contains("Environment") && !text.contains("another one"), "{text}");
}

#[test]
fn takes_the_place_of_one_that_runs() {
    let place = Place::new("update");
    place.publish_file(&system("curl.exe"), &target());
    fs::create_dir_all(place.typhon().parent().expect("it has one")).expect("it can be made");
    fs::copy(system("ping.exe"), place.typhon()).expect("it can be copied");
    let mut old = Command::new(place.typhon());
    let mut old = old.args(["-n", "300", "127.0.0.1"]).stdout(Stdio::null()).spawn().expect("it starts");
    let (code, text) = place.run(&[]);
    old.kill().expect("it is ours");
    old.wait().expect("it ends");
    assert_eq!((code, place.files().len()), (Some(0), 2), "{text}");
    place.installs(&[]);
    assert!(fs::read(place.typhon()).ok() == fs::read(system("curl.exe")).ok());
}

#[test]
fn takes_a_version_and_a_folder() {
    let place = Place::new("choice");
    place.publish_file(&system("curl.exe"), &target());
    let folder = place.folder.join("a folder [1]");
    let version = concat!("v", env!("CARGO_PKG_VERSION"));
    let chosen = [("TYPHON_VERSION", version), ("TYPHON_INSTALL_DIR", folder.to_str().expect("it is text"))];
    let (code, text) = place.run(&chosen);
    assert_eq!((code, place.files()), (Some(0), vec![]), "{text}");
    assert!(folder.join("typhon.exe").exists(), "{text}");
    place.refuses(&[("TYPHON_VERSION", "9.9.9")], "there is no Typhon 9.9.9");
}

#[test]
fn refuses_what_is_damaged() {
    let place = Place::new("damaged");
    let archive = place.publish_file(&system("curl.exe"), &target());
    place.installs(&[]);
    let mut bytes = fs::read(&archive).expect("it is there");
    *bytes.last_mut().expect("it isn't empty") ^= 1;
    fs::write(&archive, bytes).expect("it can be written");
    place.refuses(&[], "the download is damaged");

    let text = place.folder.join("text.exe");
    fs::write(&text, "no program").expect("it can be written");
    place.publish_file(&text, &target());
    place.refuses(&[], "Typhon doesn't start on this system");
}

#[test]
fn says_what_is_missing() {
    let place = Place::new("missing");
    place.refuses(&[], "there is no release of Typhon yet");
    place.refuses(&[("TYPHON_RELEASES", "http://127.0.0.1:1")], "can't download http://127.0.0.1:1/");
    place.publish_file(&system("curl.exe"), "another-system");
    place.refuses(&[], "this release has nothing for");
}

#[test]
fn does_nothing_when_cut_off() {
    let place = Place::new("cut");
    place.publish_file(&system("curl.exe"), &target());
    let (code, text) = place.shell(
        "$lines = $script.TrimEnd() -split \"`n\"; foreach ($count in 1..($lines.Length - 1)) {
            try { Invoke-Expression ($lines[0..($count - 1)] -join \"`n\") } catch {}
        }; exit 5",
        &[],
    );
    assert_eq!((code, place.asked.load(Ordering::Relaxed), place.files()), (Some(5), 0, vec![]), "{text}");
}
