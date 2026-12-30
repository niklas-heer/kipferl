# behaviour: builtins.oct.writes-octal-digits
class Eight:
    def __index__(self):
        return 8


print(oct(8), oct(-8), oct(0), oct(True), oct(Eight()), oct(2**62), oct(0o755))
for value in (1.5, "8", None):
    try:
        print(oct(value))
    except TypeError as error:
        print(error)
