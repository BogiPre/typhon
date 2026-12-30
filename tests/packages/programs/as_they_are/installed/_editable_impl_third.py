from editables.redirector import RedirectingFinder as F

F.install()
F.map_module("third", "{PROJECT}/libs/third/__init__.py")
