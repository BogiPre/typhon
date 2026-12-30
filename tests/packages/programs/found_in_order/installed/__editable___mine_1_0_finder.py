from __future__ import annotations
import sys
from importlib.machinery import PathFinder
from importlib.util import module_from_spec, spec_from_file_location
from pathlib import Path

MAPPING: dict[str, str] = {'corp.tools': '{PROJECT}/mine/corp/tools', 'twice': '{PROJECT}/mine/twice.py'}
NAMESPACES: dict[str, list[str]] = {'corp': ['{PROJECT}/mine/corp']}


class _EditableFinder:
    @classmethod
    def find_spec(cls, fullname, _path=None, _target=None):
        if fullname in NAMESPACES:
            return PathFinder.find_spec(fullname, [str(Path(NAMESPACES[fullname][0]).parent)])
        if fullname in MAPPING:
            place = Path(MAPPING[fullname])
            file = place / "__init__.py" if place.is_dir() else place
            return spec_from_file_location(fullname, file)
        return None


def install():
    sys.meta_path.append(_EditableFinder)
