# behaviour: sys.argv.starts-with-the-name-as-typed
import os
import sys

print(sys.argv)
print(os.path.isabs(__file__), os.path.basename(__file__))
