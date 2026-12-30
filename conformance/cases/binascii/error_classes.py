# behaviour: binascii.Error.catches-only-errors-of-binascii
# behaviour: binascii.Incomplete.is-a-class-of-its-own
# behaviour: binascii.unhexlify.raises-binascii-error
# behaviour: binascii.a2b_hex.raises-binascii-error
import binascii


def caught(function, *arguments, **options):
    """Tell which handler takes the error."""
    try:
        function(*arguments, **options)
    except binascii.Incomplete as error:
        return "Incomplete", type(error).__name__, error.args
    except binascii.Error as error:
        return "Error", type(error) is binascii.Error, error.args
    except ValueError as error:
        return "ValueError", type(error).__name__, isinstance(error, binascii.Error)


for kind in (binascii.Error, binascii.Incomplete):
    print(kind, kind.__name__, kind.__module__, kind.__bases__, kind is ValueError)
print(issubclass(ValueError, binascii.Error), issubclass(binascii.Incomplete, ValueError))
def fail(error):
    raise error


print(caught(fail, binascii.Incomplete("part")), caught(fail, binascii.Error("own", 1)), caught(fail, ValueError("another")))
print(caught(int, "x")[:2], caught(bytes.fromhex, "zz")[:2])
for text in ("abc", b"zz", "\xe9\xe9"):
    print(text, caught(binascii.unhexlify, text), caught(binascii.a2b_hex, text))
print(caught(binascii.a2b_base64, "abc"), caught(binascii.a2b_base64, "\xe9"))
print(caught(binascii.a2b_base64, b"=abc", strict_mode=True))
