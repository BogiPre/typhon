"""Every module comes from the first place that Python looks in, and only by its exact name."""

import both
import only_user
import twice
from corp.tools.hammers import hammer
from old_words import WORDS

try:
    import TWICE
except ImportError as error:
    print("not", error)
else:
    print(TWICE)

print(both.PLACE, only_user.PLACE, twice.PLACE, hammer())
print(WORDS, [len(word) for word in WORDS])
