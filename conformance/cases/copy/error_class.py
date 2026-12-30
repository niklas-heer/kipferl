# behaviour: copy.Error.catches-only-errors-of-copy
import copy

print(copy.Error, copy.Error.__name__, copy.Error.__module__, copy.Error.__bases__)
print(copy.error is copy.Error, issubclass(copy.Error, RuntimeError), issubclass(RuntimeError, copy.Error))
for error in (RuntimeError("another"), copy.Error("own")):
    try:
        raise error
    except copy.Error as caught:
        print("copy.Error", caught)
    except RuntimeError as caught:
        print("RuntimeError", caught)
