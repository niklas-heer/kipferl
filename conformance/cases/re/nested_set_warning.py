# behaviour: re.compile.warns-about-nested-sets
# known-failure[built]: kipferl build refuses to import warnings, although kipferl run knows it
# known-signature[built]: kipferl build failed: Error: Build failed: case.py:3: unsupported import 'warnings'. Add a local warnings/__init__.py or warnings.py, use 'kipferl add <distribution>' for a compatible PyPI package, or
import re
import warnings

with warnings.catch_warnings(record=True) as caught:
    warnings.simplefilter("always")
    print(re.compile("[[a]").match("[").group())
    re.compile("[a&&b]")
for warning in caught:
    print(warning.category.__name__, warning.message)
