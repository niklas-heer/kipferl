# behaviour: builtins.list.can-be-extended
# known-failure: a class cannot extend int, str, list and most other built-in types
# known-signature: TypeError: type 'list' is not an acceptable base type
# known-about: syntax.ClassDef
class Stack(list):
    def push(self, value):
        self.append(value)
        return self

    def __repr__(self):
        return f"Stack({super().__repr__()})"


stack = Stack([1, 2]).push(3)
print(stack, len(stack), stack[0], stack[-1], stack[1:])
print(isinstance(stack, list), stack == [1, 2, 3], stack + [4], 2 in stack)
print(sorted(Stack("bca")), [value * 2 for value in stack])
stack.pop()
stack.extend("ab")
print(stack, type(stack).__name__, type(stack[:]).__name__)
