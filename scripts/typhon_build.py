"""What `uv build` and `pip` call for a project with `build-backend = "typhon_build"`.

See PEP 517 and PEP 660. The program `typhon` from the same package does the work.
"""

import os
import shutil
import subprocess
import sys
import tempfile

Settings = dict[str, str | list[str]] | None


def _build(kind: str, folder: str) -> str:
    # Of two wheels, the caller wants the last one, which has the compiled code.
    with tempfile.TemporaryDirectory() as made:
        done = subprocess.run(["typhon", "build", kind, ".", "-o", made], stdout=subprocess.PIPE, text=True)
        if done.returncode != 0:
            sys.exit(done.returncode)
        path = done.stdout.splitlines()[-1]
        shutil.copy(path, folder)
        return os.path.basename(path)


def build_wheel(wheel_directory: str, config_settings: Settings = None, metadata_directory: str | None = None) -> str:
    return _build("--wheel", wheel_directory)


def build_editable(wheel_directory: str, config_settings: Settings = None, metadata_directory: str | None = None) -> str:
    return _build("--editable", wheel_directory)


def build_sdist(sdist_directory: str, config_settings: Settings = None) -> str:
    return _build("--sdist", sdist_directory)
