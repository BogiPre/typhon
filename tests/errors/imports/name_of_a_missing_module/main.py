"""A name that only a missing import sets still belongs to the function, whatever it is outside."""

import json


def with_handler() -> str:
    try:
        import nowhere_to_be_found as json
    except ImportError:
        pass
    return json.dumps([1])


print(json.dumps([2]), with_handler())
