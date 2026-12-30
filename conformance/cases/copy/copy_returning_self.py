# behaviour: copy.copy.uses-the-copy-hook
import copy


class Single:
    def __copy__(self):
        return self


one = Single()
print(copy.copy(one) is one, copy.copy([one])[0] is one)
