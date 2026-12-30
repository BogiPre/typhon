import importlib.util
import sys


class RedirectingFinder:
    _redirections = {}

    @classmethod
    def install(cls):
        sys.meta_path.insert(0, cls)

    @classmethod
    def map_module(cls, name, path):
        cls._redirections[name] = path

    @classmethod
    def find_spec(cls, fullname, path=None, target=None):
        if fullname not in cls._redirections:
            return None
        return importlib.util.spec_from_file_location(fullname, cls._redirections[fullname])
