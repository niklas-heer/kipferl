# behaviour: warnings.simplefilter.the-first-match-wins
# behaviour: warnings.resetwarnings.removes-every-filter
import warnings

warnings.resetwarnings()
print(warnings.filters)
warnings.simplefilter("error")
warnings.simplefilter("ignore", category=UserWarning)
warnings.simplefilter("ignore", DeprecationWarning, append=True)
for category in (UserWarning, DeprecationWarning, RuntimeWarning):
    try:
        warnings.warn("a", category)
        print("no error")
    except Warning as error:
        print(type(error).__name__, error)
with warnings.catch_warnings(record=True) as found:
    warnings.resetwarnings()
    warnings.simplefilter("always")
    warnings.warn("b")
    warnings.warn("b")
print([str(item.message) for item in found])
warnings.simplefilter("error", lineno=3)
warnings.resetwarnings()
print(warnings.filters)
for arguments in (("wrong",), ("error", UserWarning, -1)):
    try:
        warnings.simplefilter(*arguments)
        print("accepted")
    except (AssertionError, ValueError) as error:
        print(type(error).__name__)
