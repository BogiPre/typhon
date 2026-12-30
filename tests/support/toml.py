"""Prints documents in TOML, right ones and wrong ones, and what Python reads in each, for a test of the reader that
Typhon has for `pyproject.toml`."""

import tomllib

# fmt: off
DOCUMENTS = [
    'a = 1979-05-27 07:32:00Z', 'a = 1979-05-27T07:32:00Z', 'a = 07:32:00', 'a = 1.2.3', 'a = 2026-99-99', 'a = 01',
    'a = 0x1F', 'a = 0xZZ', 'a = 1__0', 'a = _1', 'a = +nan', 'a = -inf', 'a = 1e', 'a = .5', 'a = 5.', 'a = +0x1',
    '[a]\n[a]', '[a]\nb=1\n[a]', '[a.b]\n[a]', '[a]\n[a.b]\n[a]', '[a.b]\nx=1\n[a]\nb.y=2', 'a.b=1\n[a]\nc=2',
    '[a]\nb.c=1\n[a.b]\nd=1', 'a={b=1}\na.c=2', 'a={b=1}\n[a.c]', 'a={b=1}\n[a]', 'a=[{b=1}]\n[a.c]',
    'a=[{b=1}]\n[[a]]', 'a=[]\n[[a]]', '[[a]]\n[a]', '[a]\n[[a]]', '[[a.b]]\n[a]\nc=1', '[[a]]\n[a.b]\n[a.b]',
    '[[a]]\n[a.b]\n[[a]]\n[a.b]', 'a={b=1,}', 'a={\nb=1\n}', 'a={b.c=1, b.d=2}', 'a={b={c=1}, b.d=2}', 'a={b=1, b=2}',
    'a = [1,,2]', 'a = [,]', 'a=[1,2,]', 'a=[\n1 #x\n,2]', 'a = "x\\\ty"', 'a = """x\\   \n  y"""',
    'a = """x\\   y"""', 'a = "x\\ y"', 'a = "x\\\ny"', 'a = "\\x41"', 'a = "\\e"', 'a = "\\/"', 'a = "\t"',
    'a = "\x02"', "a = '\x02'", 'a = 1 # \x02', 'a = "\x7f"', 'a = "\x85"', 'a = 1\rb = 2', 'a = 1\r\nb = 2',
    'a = """\r\nx\r\ny"""', "a = '''\r\nx\r\ny'''", 'a = """x\ry"""', 'a = "x\ry"', '\ra = 1', '\x0ba=1', '\x0ca = 1',
    "a = ''''x'''", "a = '''x''''", "a = '''x'''''", "a = '''x''''''", 'a = """"x"""', 'a = """"""', 'a = """"""""',
    'a = """x"""""""', 'a = """\\""""', 'a = "" "x"', '"" = 1', "'' = 1", '"a\\nb" = 1', '"""a""" = 1', "'''a''' = 1",
    'a b = 1', 'a. b . c = 1', 'a.\nb = 1', 'é = 1', '1 = 2', '1.2 = 3', '- = 1', 'true = 1', 'a = True', 'a = truex',
    'a = nan1', 'a = inf', '[ a . b ]\nc=1', '[a ]b=1', '[a]b=1', '[a] # x', '[[a] ]', '[ [a]]', '[]', '[a.]', '[.a]',
    '[a..b]', 'a = 1 b = 2', 'a = 1,', 'a =\n1', 'a\n= 1', '=1', 'a', 'a =', 'a = "\\uD800"', 'a = "\\U00110000"',
    'a = "\\u00e9"', 'a = "\\u+0e9"', '\ufeffa = 1', 'a = "x" \t # y', 'a = [ [1,2], ["a"] ]', 'a = {}', 'a = { }',
    'a = { # x\n}', 'a = "x"\n\n\n[b]\n[b.c]\n', 'a.b.c = 1\na.b.d = 2', 'a.b = 1\na.b.c = 2',
    'a = 1979-05-27t07:32:00.5+01:00', 'a = 1979-05-27 # x', 'a = 1979-05-27 07', '[a]\nb=1\n[c]\n[a.d]',
    '[a.b.c]\n[a.b]\nd=1\n[a]\nd=2', '[a]\n[a.b]\n[[a.b]]', 'a = 1\xa0', '\xa0a = 1', 'a = "xxxxxxxxxx',
    '[fruit]\napple.color = 1\n[fruit.apple]', '[fruit]\napple.taste.sweet = true\n[fruit.apple.taste]',
    '[fruit]\napple.color=1\n[fruit.apple.texture]\nsmooth=true', 'a = +1_000', 'a = 1_', 'a = 1._0', 'a = --1',
    'a = 07:32', 'a=1979-05-27 07:32', 'a = 0x_1', 'a=1e5', 'a = 1.e5', 'a= -0', 'a=2023-02-30', 'a=2024-02-29',
    'a=1900-02-29', 'a=2000-02-29', 'a=2026-04-31', 'a=0000-01-01', 'a=2026-00-10', 'a = 07:32:60', 'a = 24:00',
    'a = 07:60', 'a = 07:3', 'a = 07:32:00.', 'a = 1979-05-27T07:32:00-24:00', 'a = 1979-05-27T07:32:00-07:00',
    'a = 1979-05-27T', 'a = 1979-5-27', 'a = 1979-05-2', 'a={b=1,\n c=2,}', '# \x01', '# \t é', 'a = 1 # \x7f',
    'a = "\\x4"', 'a="""\\\n\n  x"""', 'a="""\\  \n x"""', 'a="""\\', 'a="""x""', "a='''", '[a]\nb.c=1\nb.d=2',
    'a={b=[],b.d=2}', 'a={b=[{c=1}],b.d=2}', '[a.b.c]\nz=1\n[a]\nb.t=1', '[a]\nb.c.d=1\nb.c.e=2\n[a.b.x]',
    '[a]\nb.c.d=1\n[a.b.c]', 'a."".b=1', 'a = 1979-05-27t07:32z', 'a=12:30:61', 'a=1 \x0b', 'a={,}', 'a={b=1 c=2}',
    'a=[1 2]', 'a={b=1', 'a=[1', 'a = truefalse', 'a=+true', 'a=+-nan', 'a=0b102', 'a=0o78', 'a=0o17', 'a=0b1_0',
    'a=0xdead_BEEF', 'a=0XFF', 'a = 0.1_0', 'a = 0.1e+1_0', 'a=1E-3', 'a=1e+', 'a=\n1', '[a\n]', '[ a."b c".\'d\' ]',
    '[[ a.b ]]\nc=1\n[[a.b]]\nc=2', '[[a]]\nb=1\n[[a.c]]\n[a.c.d]\n[[a]]\n[a.c]', 'a=1\r', 'a="""x\\\r\n  y"""',
    'a.b.c=1\n[a.b]', '[a]\nb=1\n[a.b.c]', 'a=[[1]]\n[[a]]', 'a.b=[]\n[[a.b]]', '"a.b"=1\na.b=2', 'a=1\n"a"=2',
    'a = "\\b\\f\\r\\n\\t\\"\\\\"', 'a = "\\U0001F600"', 'a = "\\u12"', "a = '\\'", 'a = 1#x', '[a]#x', 'a = "x"y',
    'a.b = {c = {d = 1}}\na.b.c.e = 2',
    "a = " + "[" * 100 + "]" * 100, "a = " + "[" * 9000, "a = " + "{a = " * 9000,
    ".".join("a" * 300) + " = 1", ".".join("a" * 9000) + " = 1",
]
# fmt: on


def shown(value: object) -> str:
    if isinstance(value, dict):
        return "{" + "".join(f"{shown(name)}={shown(inner)} " for name, inner in value.items()) + "}"
    if isinstance(value, list):
        return "[" + "".join(f"{shown(inner)} " for inner in value) + "]"
    if isinstance(value, str):
        return "'" + ".".join(f"{ord(c):x}" for c in value) + "'"
    # Nobody has to calculate with a number or a date in there.
    return str(value) if isinstance(value, bool) else "other"


for document in DOCUMENTS:
    try:
        answer = shown(tomllib.loads(document))
    except (tomllib.TOMLDecodeError, RecursionError):
        answer = "wrong"
    print(document.encode().hex(), answer)
