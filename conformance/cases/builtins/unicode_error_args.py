# behaviour: builtins.UnicodeDecodeError.args-hold-every-field
# behaviour: builtins.UnicodeEncodeError.args-hold-every-field
# known-failure: args holds only the text of the error
# known-signature: stdout line 1: expected "('utf-8', b'ab\\xff', 2, 3, 'invalid start byte')", got '("\'utf-8\' codec can\'t decode byte 0xff in position 2: invalid start byte",)'
# known-about: builtins.UnicodeDecodeError, builtins.UnicodeEncodeError
try:
    b"ab\xff".decode("utf-8")
except UnicodeDecodeError as error:
    print(error.args)
try:
    "ab\u00e9".encode("ascii")
except UnicodeEncodeError as error:
    print(error.args)
