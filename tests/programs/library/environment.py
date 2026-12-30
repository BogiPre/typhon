"""`os.environ`, which is a mapping of its own kind."""

import os

print({**os.environ}["PATH"] == os.environ["PATH"], dict(os.environ) == os.environ, len(os.environ) > 1)
os.environ["A"] = "1"
print("A" in os.environ, os.environ.pop("A"), os.environ.get("A"), os.environ.get("A", "b"), os.getenv("A", "x"))
print(repr(os.environ)[:9], os.environ.copy() == dict(os.environ), (os.environ | {"Z": "q"})["Z"])
try:
    os.environ["B=C"] = "1"
except ValueError as error:
    print(error)
try:
    del os.environ["none"]
except KeyError as error:
    print(repr(error))
os.environ["Q"] = "r"
os.environ.update({"R": "s"})
os.environ.update(S="t")
os.environ.setdefault("S", "u")
print([os.environ[n] for n in "QRS"], sorted(k for k in os.environ if len(k) == 1 and k in "QRS"), type(os.environ))
for k, v in os.environ.items():
    if k == "Q":
        print(k, v)
print(os.path.expandvars("$Q/${R}/$NONE"), os.path.expanduser("~") != "~")
env = os.environ
print(env["Q"], isinstance(env, dict), "Q" in env.keys(), "r" in env.values())
