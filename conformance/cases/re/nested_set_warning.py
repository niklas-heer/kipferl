# behaviour: re.compile.warns-about-nested-sets
import re
import warnings

with warnings.catch_warnings(record=True) as caught:
    warnings.simplefilter("always")
    print(re.compile("[[a]").match("[").group())
    re.compile("[a&&b]")
for warning in caught:
    print(warning.category.__name__, warning.message)
