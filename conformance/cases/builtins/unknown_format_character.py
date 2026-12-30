# behaviour: builtins.str.percent-names-an-unknown-format-character
# behaviour: builtins.int.bit_length.accepts-a-bool

for text in ("%z", "%z %s", "abc%y", "ä%%%y", "%é", "%5"):
    try:
        print(str.__mod__(text, 1))
    except ValueError as error:
        print(ascii(text), error)

print(int.bit_length(True), int.bit_count(True), int.to_bytes(True, 2, "big"), int.__add__(True, 1))
