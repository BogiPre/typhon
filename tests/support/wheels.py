"""Shows what is in wheels and source archives, and unpacks a wheel like an installer:

    python3 tests/support/wheels.py FILE [FOLDER]
"""

import base64
import csv
import hashlib
import io
import re
import sys
import tarfile
import zipfile
from pathlib import Path

# Compiled files and their platforms differ from system to system.
PLATFORM = re.compile(r"(macosx|manylinux)_\w+")


def show(name: str, data: bytes) -> None:
    if name.endswith((".so", "RECORD")) or "/scripts/" in name:
        print(f"== {name}")
    else:
        print(f"== {name}\n{PLATFORM.sub('PLATFORM', data.decode())}", end="")


def show_wheel(path: Path) -> None:
    print(PLATFORM.sub("PLATFORM", path.name))
    with zipfile.ZipFile(path) as archive:
        assert archive.testzip() is None
        names = archive.namelist()
        (record,) = [name for name in names if name.endswith(".dist-info/RECORD")]
        rows = list(csv.reader(io.StringIO(archive.read(record).decode())))
        assert [name for name, _, _ in rows] == names, "RECORD lists other files"
        for name, digest, size in rows:
            data = archive.read(name)
            if name != record:
                expected = base64.urlsafe_b64encode(hashlib.sha256(data).digest()).rstrip(b"=").decode()
                assert (digest, size) == (f"sha256={expected}", str(len(data))), name
            mode = archive.getinfo(name).external_attr >> 16
            assert (mode & 0o111 != 0) == (name.endswith(".so") or "/scripts/" in name), name
            show(name, data)


def show_source(path: Path) -> None:
    print(path.name)
    with tarfile.open(path) as archive:
        for entry in archive:
            file = archive.extractfile(entry)
            assert file is not None and (entry.uid, entry.uname, entry.mtime) == (0, "", 0)
            show(entry.name, file.read())


def install(path: Path, folder: Path) -> None:
    with zipfile.ZipFile(path) as archive:
        for name in archive.namelist():
            place = folder / re.sub(r"^[^/]*\.data/scripts/", "bin/", name)
            place.parent.mkdir(parents=True, exist_ok=True)
            place.write_bytes(archive.read(name))
            place.chmod(archive.getinfo(name).external_attr >> 16 & 0o777)


if len(sys.argv) == 3:
    install(Path(sys.argv[1]), Path(sys.argv[2]))
elif sys.argv[1].endswith(".whl"):
    show_wheel(Path(sys.argv[1]))
else:
    show_source(Path(sys.argv[1]))
