# behaviour: syntax.Nonlocal.rebinds-enclosing-name
# known-failure: nonlocal is not supported
# known-signature: SyntaxError: expected statement end
def counter(start):
    count = start

    def step(by=1):
        nonlocal count
        count += by
        return count

    return step


first, second = counter(0), counter(10)
print(first(), first(), first(5), second(), first())
