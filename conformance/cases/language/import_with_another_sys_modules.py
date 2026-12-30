# behaviour: sys.modules.stays-in-use-after-an-assignment
# file: one.py "print('one runs')\n"
# file: two.py "print('two runs')\n"
import sys

import one

before = sys.modules
sys.modules = {}
import one
import two
import two as again

print("one" in sys.modules, "two" in sys.modules, "two" in before, again is two)
del before["one"]
import one

print("one" in sys.modules, "one" in before)
del sys.modules["two"]
import two

print(two is again, "sys" in sys.modules)
sys.modules = before
import two

print(two is before["two"], two is again)
