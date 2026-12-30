# Later: CodeType ExitStack Pdb PdbPyReplInput Restart TESTCMD attach closing contextmanager deprecated exit_with_permission_help_text find_first_executable_line find_function get_default_backend help lasti2lineno line_prefix main parse_args pm post_mortem run runcall runctx runeval set_default_backend set_trace_async test
# Stopping in the middle of a program. There is no debugger yet, so only going past it works.
import os

def RefuseLater(allowed: bool, text: str) -> None: ...

def _breakpoint() -> None:
    is_off = os.environ.get("PYTHONBREAKPOINT") == "0"
    RefuseLater(is_off, "stopping at a `breakpoint()` is not supported yet; with PYTHONBREAKPOINT=0 it does nothing")

def set_trace() -> None:
    RefuseLater(False, "`pdb.set_trace` is not supported yet")
