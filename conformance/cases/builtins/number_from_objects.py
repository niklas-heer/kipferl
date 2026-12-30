# behaviour: builtins.float.asks-the-object
class Number:
    def __init__(self, value):
        self.value = value

    def __float__(self):
        return self.value

    def __int__(self):
        return self.value


class Index:
    def __index__(self):
        return 7


for convert, value in [(float, Number(2.5)), (int, Number(8)), (float, Index()), (int, Index()), (float, Number(1)), (int, Number(2.5)), (float, None), (int, []), (float, [])]:
    try:
        print(convert(value))
    except TypeError as error:
        print(type(error).__name__, error)
print("%.1f %d %x" % (Number(1.25), Number(3), Index()))
