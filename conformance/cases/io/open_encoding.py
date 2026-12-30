# behaviour: builtins.open.encoding-decodes-text
# file: utf8.txt "gr\u00fc\u00dfe \u2603\n"
# file: latin.txt b"gr\xfc\xdfe\n"
# known-failure: open() takes no keyword arguments
# known-signature: TypeError: nativefunc does not accept keyword arguments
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
