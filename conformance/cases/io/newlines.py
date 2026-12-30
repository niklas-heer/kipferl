# behaviour: builtins.open.newline-controls-line-ends
# file: mixed.txt "a\r\nb\rc\n"
print(repr(open("mixed.txt").read()), repr(open("mixed.txt", newline="").read()))
print(open("mixed.txt", newline="").readlines(), open("mixed.txt", newline="\n").readlines())
with open("out.txt", "w", newline="\r\n") as file:
    file.write("x\ny\n")
print(open("out.txt", "rb").read())
