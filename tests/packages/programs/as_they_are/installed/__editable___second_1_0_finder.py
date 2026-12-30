from __future__ import annotations
import sys
from importlib.util import spec_from_file_location
from pathlib import Path

MAPPING: dict[str, str] = {'second': '{PROJECT}/libs/second/code', 'single': '{PROJECT}/libs/second/single.py'}
NAMESPACES: dict[str, list[str]] = {}
PATH_PLACEHOLDER = '__editable__.second-1.0.finder' + ".__path_hook__"


class _EditableFinder:
    @classmethod
    def find_spec(cls, fullname, _path=None, _target=None):
        parent, _, child = fullname.rpartition(".")
        if fullname in MAPPING:
            place = Path(MAPPING[fullname])
            file = place / "__init__.py" if place.is_dir() else place
            return spec_from_file_location(fullname, file)
        return None


def install():
    sys.meta_path.append(_EditableFinder)
