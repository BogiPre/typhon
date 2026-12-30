"""Projects that were installed as they are, and a package that comes in two parts."""

import acme.auth
import single
from acme.cloud.disks import disks
from first.words import shout
from second import double
from third import triple

print(acme.auth.user("me"), disks())
print(shout("hello"), double(4), triple(4), single.VALUE)
