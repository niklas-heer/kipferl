# behaviour: syntax.ImportFrom.missing-name-in-a-module
# behaviour: builtins.ImportError.name-of-the-module
# behaviour: builtins.exec.imports-a-missing-name
# file: shop.py "price = 5\n"
import os

for source in ("from math import nothing", "from shop import nothing", "from os.path import nothing"):
    try:
        exec(source)
    except ImportError as error:
        text = str(error).split(" (")[0]
        print(type(error).__name__, error.name, text)

try:
    from shop import nothing
except ImportError as error:
    print(type(error).__name__, os.path.basename(error.path), str(error).endswith("shop.py)"))
