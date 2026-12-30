# behaviour: builtins.input.prompt-and-line
# behaviour: builtins.input.end-of-the-input
# stdin: "first\n  second  \n\nlast"
print(repr(input()))
print(repr(input("name? ")))
print(repr(input(3)))
print(repr(input("")))
try:
    input("more? ")
except EOFError as error:
    print(type(error).__name__, error.args)
for arguments in ((1, 2),):
    try:
        input(*arguments)
    except TypeError as error:
        print(type(error).__name__)
