"""Makes what package managers need from the archives of a release:

    python3 scripts/packages.py dist

`dist` has the archives of `scripts/package.sh`. This writes wheels for PyPI, a formula for Homebrew, and
manifests for Scoop and winget into folders next to them. It publishes nothing.
"""

import hashlib
import json
import re
import sys
import tarfile
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "crates/typhon/src"))

from wheel import Wheel, platform_of  # noqa: E402

# `typhon` belongs to somebody else on PyPI and on crates.io. This is the only place with the name there.
PYPI = "typhon-compiler"
WINGET = "Liteykin.Typhon"
PUBLISHER = "Liteykin"
PROJECT = "https://github.com/Liteykin/typhon"
ABOUT = "Turns fully typed Python into native code"
LICENSE = "MIT OR Apache-2.0"

# The systems of Homebrew, and how a release calls them.
BREW = [
    ("on_macos", "on_arm", "aarch64-apple-darwin"),
    ("on_linux", "on_arm", "aarch64-unknown-linux-gnu"),
    ("on_linux", "on_intel", "x86_64-unknown-linux-gnu"),
]
# The processors of Windows, for Scoop and for winget.
WINDOWS = [("64bit", "x64", "x86_64-pc-windows-msvc"), ("arm64", "arm64", "aarch64-pc-windows-msvc")]


class Archive:
    """One archive of a release."""

    def __init__(self, path: Path, version: str) -> None:
        self.name = path.name
        self.folder = re.sub(r"\.(tar\.gz|zip)$", "", path.name)
        self.target = self.folder.removeprefix(f"typhon-{version}-")
        self.address = f"{PROJECT}/releases/download/v{version}/{path.name}"
        self.digest = hashlib.sha256(path.read_bytes()).hexdigest()
        self.path = path

    def read(self, name: str) -> bytes:
        inside = f"{self.folder}/{name}"
        if self.path.suffix == ".zip":
            with zipfile.ZipFile(self.path) as archive:
                return archive.read(inside)
        with tarfile.open(self.path) as packed:
            file = packed.extractfile(inside)
            assert file is not None, f"{self.name} has no {name}"
            return file.read()


def wheel(archive: Archive, version: str, folder: Path) -> None:
    """A wheel with the program and what builds wheels with it."""
    is_windows = "windows" in archive.target
    program = "typhon.exe" if is_windows else "typhon"
    data = archive.read(program)
    platform = {"x86_64": "win_amd64", "aarch64": "win_arm64"}[archive.target.split("-")[0]] if is_windows else ""
    tag = f"py3-none-{platform or platform_of(archive.name, data)}"
    stem = f"{PYPI.replace('-', '_')}-{version}"
    info = f"{stem}.dist-info"
    made = Wheel(folder / f"{stem}-{tag}.whl", info)
    made.put(f"{stem}.data/scripts/{program}", data, 0o755)
    made.put("typhon_build.py", (ROOT / "scripts/typhon_build.py").read_bytes())
    licenses = ["LICENSE-APACHE", "LICENSE-MIT", "third-party.md"]
    for name in licenses:
        made.put(f"{info}/licenses/{name}", archive.read(name))
    lines = [
        "Metadata-Version: 2.4",
        f"Name: {PYPI}",
        f"Version: {version}",
        f"Summary: {ABOUT}",
        f"License-Expression: {LICENSE}",
        *(f"License-File: {name}" for name in licenses),
        f"Project-URL: Repository, {PROJECT}",
        "Description-Content-Type: text/markdown",
    ]
    made.put(f"{info}/METADATA", ("\n".join(lines) + "\n\n").encode() + archive.read("README.md"))
    made.put(f"{info}/WHEEL", f"Wheel-Version: 1.0\nGenerator: typhon\nRoot-Is-Purelib: false\nTag: {tag}\n".encode())
    made.close()


def homebrew(archives: dict[str, Archive], version: str) -> str:
    parts = ""
    for system in ("on_macos", "on_linux"):
        parts += f"\n  {system} do\n"
        for _, processor, target in (row for row in BREW if row[0] == system and row[2] in archives):
            archive = archives[target]
            parts += f'    {processor} do\n      url "{archive.address}"\n      sha256 "{archive.digest}"\n    end\n'
        parts += "  end\n"
    return f"""class Typhon < Formula
  desc "{ABOUT}"
  homepage "{PROJECT}"
  version "{version}"
  license any_of: ["MIT", "Apache-2.0"]
{parts}
  def install
    bin.install "typhon"
  end

  test do
    (testpath/"hello.py").write "print('hello')"
    assert_equal "hello", shell_output("#{{bin}}/typhon run hello.py").strip
  end
end
"""


def scoop(archives: dict[str, Archive], version: str) -> str:
    rows = {
        name: {"url": archives[target].address, "hash": archives[target].digest, "extract_dir": archives[target].folder}
        for name, _, target in WINDOWS
        if target in archives
    }
    about = {"version": version, "description": ABOUT, "homepage": PROJECT, "license": LICENSE.replace(" OR ", "|")}
    return json.dumps({**about, "architecture": rows, "bin": "typhon.exe", "checkver": "github"}, indent=4) + "\n"


def winget(archives: dict[str, Archive], version: str) -> dict[str, str]:
    def manifest(kind: str, body: str) -> str:
        start = f"PackageIdentifier: {WINGET}\nPackageVersion: {version}\n"
        return f"{start}{body}ManifestType: {kind}\nManifestVersion: 1.10.0\n"

    installers = "InstallerType: zip\nNestedInstallerType: portable\nInstallers:\n"
    for _, name, target in WINDOWS:
        if target in archives:
            archive = archives[target]
            installers += f"""- Architecture: {name}
  InstallerUrl: {archive.address}
  InstallerSha256: {archive.digest.upper()}
  NestedInstallerFiles:
  - RelativeFilePath: {archive.folder}\\typhon.exe
    PortableCommandAlias: typhon
"""
    about = f"""PackageLocale: en-US
Publisher: {PUBLISHER}
PackageName: Typhon
PackageUrl: {PROJECT}
License: {LICENSE}
ShortDescription: {ABOUT}
"""
    return {
        f"{WINGET}.yaml": manifest("version", "DefaultLocale: en-US\n"),
        f"{WINGET}.installer.yaml": manifest("installer", installers),
        f"{WINGET}.locale.en-US.yaml": manifest("defaultLocale", about),
    }


def main(folder: Path) -> None:
    (version,) = re.findall(r'^version = "(.*)"', (ROOT / "Cargo.toml").read_text(), re.MULTILINE)
    paths = [*folder.glob(f"typhon-{version}-*.tar.gz"), *folder.glob(f"typhon-{version}-*.zip")]
    archives = {archive.target: archive for archive in (Archive(path, version) for path in sorted(paths))}
    if not archives:
        sys.exit(f"error: {folder} has no archives of version {version}")
    files = {"homebrew/typhon.rb": homebrew(archives, version)}
    if any(target in archives for *_, target in WINDOWS):
        files["scoop/typhon.json"] = scoop(archives, version)
        files |= {f"winget/{name}": text for name, text in winget(archives, version).items()}
    for name, text in files.items():
        (folder / name).parent.mkdir(exist_ok=True)
        (folder / name).write_text(text)
    (folder / "pypi").mkdir(exist_ok=True)
    for archive in archives.values():
        wheel(archive, version, folder / "pypi")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
