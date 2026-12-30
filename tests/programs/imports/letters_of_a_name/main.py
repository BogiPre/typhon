"""A file with other capital letters is another module, even if the system finds it by both names."""

try:
    import Tools
except ImportError as error:
    print(error)

import tools

print(tools.NAME)
