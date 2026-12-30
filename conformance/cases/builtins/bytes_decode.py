# behaviour: builtins.bytes.decode.invalid-data-raises
data = "ä€😀a".encode()
print(data.decode(), data.decode("utf-8"), data.decode(encoding="UTF8"), data.decode("latin-1") == data.decode("iso-8859-1"), b"\xe4".decode("latin-1"))
for wrong in [b"a\xffb", b"\xe2\x82", b"\xc3", b"\x80", b"\xed\xa0\x80", b"\xc0\x80", b"\xf0\x9f\x98", b"\xf8\x88\x80\x80\x80"]:
    print([wrong.decode("utf-8", "replace"), wrong.decode(errors="ignore"), wrong.decode("utf-8", "backslashreplace"), len(wrong.decode("latin-1"))])
    try:
        wrong.decode()
    except UnicodeDecodeError as error:
        print(error, error.start, error.end, error.object == wrong)
    print(str(wrong, "utf-8", "replace"), [ord(letter) for letter in wrong.decode("utf-8", "replace")])
for encoding in ["ascii", "no-such-encoding"]:
    try:
        data.decode(encoding)
    except (UnicodeDecodeError, LookupError) as error:
        print(type(error).__name__, error)
print(str(b"\xc3\xa4", "utf-8"))
