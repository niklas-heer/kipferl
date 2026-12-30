# behaviour: binascii.hexlify.separates-groups
# behaviour: binascii.b2a_hex.separates-groups
# behaviour: binascii.b2a_base64.leaves-out-the-line-end
# behaviour: binascii.a2b_base64.refuses-other-characters-when-asked
import binascii

data = bytes(range(9, 16))
print(binascii.hexlify(data=data, sep=":"), binascii.hexlify(data, "-", 2), binascii.hexlify(data, b"_", -3), binascii.hexlify(data, bytes_per_sep=2), binascii.hexlify(data, sep="+", bytes_per_sep=-4))
print(binascii.b2a_hex(data=data, sep=b"."), binascii.b2a_hex(data, sep=" ", bytes_per_sep=3), binascii.b2a_hex(data, "\xe9", 4), binascii.b2a_hex(data, "-", 0))
for wrong in ("", "ab", "\u20ac"):
    try:
        print(binascii.hexlify(data, wrong))
    except ValueError as error:
        print(error)
print(binascii.b2a_base64(b"abcd"), binascii.b2a_base64(b"abcd", newline=False))
for text in (b"YQ==", "YWJj", b"YQ==\n", b"Y-Q==", b"=", b"YWJj=", b"YQ=a", b"YQ==a"):
    results = []
    for strict in (False, True):
        try:
            results.append(binascii.a2b_base64(text, strict_mode=strict))
        except binascii.Error as error:
            results.append(str(error))
    print(text, results)
