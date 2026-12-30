"""An `ImportError` knows the name and the path of a module, and `repr` shows what was set of them."""


class NoPlugin(ImportError):
    def __init__(self, name: str | None, text: str) -> None:
        super().__init__(text)
        self.name = name


class NoText(ImportError):
    def __init__(self, name: str) -> None:
        super().__init__()
        self.name = name


class NoFile(ModuleNotFoundError):
    pass


class Unnamed(ImportError):
    @property
    def name(self) -> str:
        return "its own"


def show(error: Exception) -> None:
    print(repr(error), str(error), error.args)


show(NoPlugin("shapes", "no plugin"))
show(NoText("shapes"))
show(NoPlugin(None, "no name"))
show(NoPlugin("it's", "()"))
show(Unnamed("a property"))
print(Unnamed("a property").name)
show(ImportError("plain"))
show(ImportError())

error = NoFile("no file", 1)
print(error.name, error.path)
error.path = "a/b.py"
show(error)
error.name = "b"
show(error)
error.path = None
show(error)
print(error.name.upper(), error.path)

try:
    raise ImportError("raised")
except (ImportError, ValueError) as raised:
    print([raised], isinstance(raised, ImportError) and raised.name)
