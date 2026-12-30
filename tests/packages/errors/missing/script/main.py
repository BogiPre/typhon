# /// script
# requires-python = ">=3.15"
# dependencies = [
#   "requests<3",
# ]
# ///
"""The project lists the package, but nobody has installed it."""

import requests

print(requests.__version__)
