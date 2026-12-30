# behaviour: base64.b64encode.uses-another-alphabet
# behaviour: base64.b64decode.uses-another-alphabet
# behaviour: base64.b64decode.refuses-other-characters-when-asked
# behaviour: base64.urlsafe_b64encode.takes-its-argument-by-name
# behaviour: base64.urlsafe_b64decode.takes-its-argument-by-name
import base64

data = b"\xfb\xff\xfe\x00"
print(base64.b64encode(data, b"-_"), base64.b64encode(s=data, altchars=b"!?"), base64.b64encode(data), base64.urlsafe_b64encode(s=data))
print(base64.b64decode(b"-__-AA==", b"-_"), base64.b64decode(s="!??+AA==", altchars="!?"), base64.b64decode(b"-__-AA=="), base64.urlsafe_b64decode(s="-__-AA=="))
for text in (b"YWJj", b"YQ==", b" YQ==", b"YQ==\n", b"YW\nJj", b"YWJj=", b"=YWJj", b"YQ=Q", b"YQ==YQ==", b"YWJj-", b"YQ", b"Y", b"===="):
    results = []
    for arguments in ({}, {"validate": True}, {"altchars": b"-_", "validate": True}):
        try:
            results.append(base64.b64decode(text, **arguments))
        except ValueError as error:
            results.append(str(error))
    print(text, results)
try:
    print(base64.b64decode(b"Y Q==", None, True))
except ValueError as error:
    print(error)
for wrong in (b"-", "abc", 5):
    for function in (base64.b64encode, base64.b64decode):
        try:
            print(function(b"aaaa", altchars=wrong))
        except (AssertionError, TypeError) as error:
            print(type(error).__name__)
