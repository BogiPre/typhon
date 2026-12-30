"""Output, arguments, files and the end of the process belong to both sides."""

import atexit
import contextlib
import io
import os
import signal
import subprocess
import sys
import tempfile
import threading

if len(sys.argv) == 1:
    # Only another process can see what is in the files after the end.
    with tempfile.TemporaryDirectory() as folder:
        log = os.path.join(folder, "log")
        for args in ["a", "ä b"], ["no output"]:
            command = [sys.executable, __file__, *args]
            done = subprocess.run(command, env={**os.environ, "LOG": log}, check=True, capture_output=True)
            print(*done.stdout.splitlines(), done.stderr, sep="\n")
            with open(log) as file:
                print(file.read(), end="")
    sys.exit()

import steps


class Broken(io.StringIO):
    def write(self, text: str) -> int:
        raise OSError("no place")


sys.unraisablehook = lambda what: print("ignored:", repr(what.exc_value), file=sys.__stdout__, flush=True)
if sys.argv[1] == "no output":
    atexit.register(setattr, sys, "stdout", Broken())
    sys.exit()

print("python: one", end="; ")
steps.say("two")
print("python: three")
with contextlib.redirect_stdout(io.StringIO()) as caught:
    steps.say("hidden")
print(repr(caught.getvalue()), steps.arguments()[1:], steps.missing("/nothing"), flush=True)
steps.part("ä\n".encode()[:1])
steps.part("ä\n".encode()[1:] + b"\xff\n")
steps.warn("to the errors")
try:
    os.stat("/nothing")
except OSError as error:
    print(error.errno)

results = []
threads = [threading.Thread(target=lambda: results.append(steps.slow(100_000))) for _ in range(4)]
for thread in threads:
    thread.start()
for thread in threads:
    thread.join()
print(len(set(results)), len(results))

caught = []
signal.signal(signal.SIGALRM, lambda *_: caught.append(1))
signal.setitimer(signal.ITIMER_REAL, 0.001)
while not caught:
    steps.slow(100_000)
print("the handler of Python still runs")


class Nested(io.StringIO):
    """Uses the module in the middle of a call of it."""

    def write(self, text: str) -> int:
        counts.add(steps.count([1, 2, 3]))
        return super().write(text)


items, counts = [], set()
with contextlib.redirect_stdout(Nested()) as caught:
    steps.fill(items)
print(items, counts, repr(caught.getvalue()))


def leave(name: str) -> None:
    kept = steps.Ended(name)
    raise KeyError(kept.name)


steps.Ended("one")
for function in leave, steps.lose:
    try:
        function("two")
    except (KeyError, ValueError) as error:
        reason = repr(error)
    print(reason)
with contextlib.redirect_stdout(Broken()):
    try:
        steps.say("three")
    except OSError as error:
        print(error, file=sys.__stdout__)
    steps.Ended("four")
    try:
        leave("five")
    except KeyError as error:
        print(repr(error), file=sys.__stdout__)
steps.note("one line")
steps.at_end("goodbye")
sys.stdout = None
steps.say("to nobody")
sys.stdout = sys.__stdout__
