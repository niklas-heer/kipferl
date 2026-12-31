# behaviour: builtins.input.reads-one-line-and-shows-the-prompt
# behaviour: builtins.input.ends-with-eoferror
# stdin: "Ada\n\n  two  words \r\nlast"
print(repr(input("Name: ")), repr(input()), repr(input("? ")), repr(input(5)))
try:
    input("more: ")
except EOFError as error:
    print(type(error).__name__, error)
