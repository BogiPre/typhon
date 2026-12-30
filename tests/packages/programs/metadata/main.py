"""What a program can ask about its packages stays the same without them."""

import importlib.metadata
from importlib.metadata import PackageNotFoundError, distribution, distributions, entry_points, files, metadata
from importlib.metadata import packages_distributions, requires, version

print(version("my-tool"), version("My.Tool"), importlib.metadata.version("plugin"), version("OLD_one"))
print(requires("my-tool"), requires("plugin"))
print(requires("old-one"))

about = metadata("my.tool")
print(about["name"], about["Summary"], about.get("nothing"), about.get_all("Classifier"), "License-Expression" in about)
print(sorted(set(about)), about.json["classifier"], about.json["keywords"], about.json["name"])
print(metadata("plugin")["Description"], metadata("plugin").json["description"])
print(about)
try:
    about["nothing"]
except KeyError as error:
    print("no", error)

points = entry_points()
print(sorted(points.groups), sorted(points.names), len(points))
for point in sorted(entry_points(group="my_tool.plugins")):
    print(point, point.module, point.attr, point.extras, point.dist.name if point.dist else "")
print(entry_points(group="my_tool.plugins", name="first"), entry_points(group="nothing"))
print(entry_points(name="own")["own"].value, sorted(points.select(module="plugin", group="my_tool.plugins").names))

for path in files("my-tool") or []:
    if path.suffix in (".py", ".txt"):
        print(path, repr(path), path.name, path.size, path.hash.mode if path.hash else None, path.locate().name)
print([str(path) for path in files("old-one") or []], files("broken"))
tool = distribution("my-tool")
print(tool.name, tool.version, (tool.read_text("WHEEL") or "").splitlines()[0], tool.read_text("nothing"))
print(sorted(dist.name for dist in distributions() if dist.read_text("METADATA") or dist.read_text("PKG-INFO")))
print(sorted(packages_distributions().items()))

for name in ["nothing", "", "broken"]:
    try:
        print(version(name))
    except PackageNotFoundError as error:
        print(error, error.name, repr(error))
    except ValueError as error:
        print(error)
    except FileNotFoundError as error:
        print(type(error).__name__, error)
