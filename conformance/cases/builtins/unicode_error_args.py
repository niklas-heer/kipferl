# behaviour: builtins.UnicodeDecodeError.args-hold-every-field
# behaviour: builtins.UnicodeEncodeError.args-hold-every-field
try:
    b"ab\xff".decode("utf-8")
except UnicodeDecodeError as error:
    print(error.args)
try:
    "ab\u00e9".encode("ascii")
except UnicodeEncodeError as error:
    print(error.args)
