# behaviour: typing.TypedDict.warns-about-fields-as-keywords
import warnings
from typing import TypedDict

with warnings.catch_warnings(record=True) as caught:
    warnings.simplefilter("always")
    Point = TypedDict("Point", x=int, y=int)
    Half = TypedDict("Half", total=False, x=int)
print(Point.__annotations__, sorted(Half.__optional_keys__), Point(x=1))
for warning in caught:
    print(warning.category.__name__, warning.message)
