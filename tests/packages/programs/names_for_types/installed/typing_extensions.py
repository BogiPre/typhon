"""A small part of what the real one does."""

import typing
import warnings

for _name in typing.__all__:
    globals()[_name] = getattr(typing, _name)
deprecated = warnings.deprecated
runtime = typing.runtime_checkable
