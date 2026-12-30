# behaviour: builtins.open.encoding-decodes-text
# file: utf8.txt "gr\u00fc\u00dfe \u2603\n"
# file: latin.txt b"gr\xfc\xdfe\n"
# known-failure: a decoding error keeps its fields as attributes, but its args hold only the text
# known-signature: stdout line 4: expected "UnicodeDecodeError ('utf-8', b'gr\\xfc\\xdfe\\n', 2, 3, 'invalid start byte')", got 'UnicodeDecodeError ("\'utf-8\' codec can\'t decode byte 0xfc in position 2: invalid sta...
# known-about: builtins.UnicodeDecodeError
with open("utf8.txt", encoding="utf-8") as handle:
    print(handle.read().encode("utf-8"))
with open("latin.txt", "r", encoding="latin-1") as handle:
    print(handle.read().encode("utf-8"))
with open("out.txt", "w", encoding="utf-8") as handle:
    print(handle.write(chr(228) + "\n"))
try:
    with open("latin.txt", encoding="utf-8") as handle:
        print(handle.read())
except UnicodeDecodeError as error:
    print(type(error).__name__, error.args)
