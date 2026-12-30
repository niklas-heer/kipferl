# behaviour: base64.b64decode.skips-other-characters
# behaviour: base64.b64decode.reports-missing-padding
import base64
import binascii

for text in ("YWJj", "YWJj\n", "YW\nJj", " YWJj ", "YW!Jj", "YR==", "YQ==YQ==", "YQ===", "YWJj=", "=", "", "-_-_"):
    print(repr(text), base64.b64decode(text), base64.b64decode(text.encode()), binascii.a2b_base64(text))
for text in ("YWJ", "YQ", "Y", "YWJjY", "YQ=", "\u00fcYWJj"):
    for decode in (base64.b64decode, base64.urlsafe_b64decode, binascii.a2b_base64):
        try:
            print(decode(text))
        except ValueError as error:
            print(error)
print(base64.urlsafe_b64decode("-_8="), base64.urlsafe_b64decode("+/8="), base64.urlsafe_b64decode("-_ 8=\n"))
large = b"abc" * 30000
print(base64.b64decode(base64.b64encode(large)) == large, base64.urlsafe_b64decode(base64.urlsafe_b64encode(large)) == large)
print(binascii.a2b_base64(binascii.b2a_base64(large)) == large)
