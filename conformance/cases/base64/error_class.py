# behaviour: base64.b64decode.raises-binascii-error
# behaviour: base64.urlsafe_b64decode.raises-binascii-error
import base64


def caught(function, *arguments, **options):
    """Tell which handler takes the error."""
    try:
        function(*arguments, **options)
    except base64.binascii.Error as error:
        return type(error).__module__, type(error).__name__, isinstance(error, ValueError), str(error)
    except ValueError as error:
        return "another error", type(error).__name__


print(caught(int, "x"))
print(caught(base64.b64decode, "abc"))
print(caught(base64.b64decode, "a$bc", validate=True))
print(caught(base64.b64decode, "\xe9"))
print(caught(base64.urlsafe_b64decode, "abcde"))

import binascii

print(base64.binascii is binascii)
