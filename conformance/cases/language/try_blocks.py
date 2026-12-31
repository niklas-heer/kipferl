# behaviour: syntax.Try.runs-else-and-finally-in-order
# behaviour: syntax.Try.finally-runs-before-the-return
# behaviour: syntax.ExceptHandler.first-matching-class-wins
# behaviour: syntax.ExceptHandler.name-is-gone-after-the-block
# behaviour: syntax.Raise.keeps-cause-and-context
def run(action):
    print("start")
    try:
        result = action()
    except ZeroDivisionError as error:
        print("zero", error)
    except (KeyError, IndexError) as error:
        print("lookup", type(error).__name__, error.args)
    except LookupError as error:
        print("other lookup", type(error).__name__, error)
    else:
        print("else", result)
    finally:
        print("finally")


class Lost(LookupError):
    pass


def lost():
    raise Lost("gone")


run(lambda: 1 // 0)
run(lambda: {}["key"])
run(lambda: [][3])
run(lost)
run(lambda: "fine")
try:
    run(lambda: int("x"))
except ValueError as error:
    print("outside", error)


def early():
    for number in range(3):
        try:
            if number == 1:
                return f"returned {number}"
        finally:
            print("clean up", number)


print(early())
error = "before"
try:
    raise KeyError("a")
except KeyError as error:
    print(repr(error))
try:
    print(error)
except NameError as problem:
    print(type(problem).__name__, problem)
try:
    try:
        raise ValueError("first")
    except ValueError as reason:
        print("because of", reason)
        raise RuntimeError("second") from reason
except RuntimeError as problem:
    print(repr(problem), repr(problem.__cause__), problem.__suppress_context__)
try:
    try:
        raise ValueError("first")
    except ValueError as reason:
        print("while handling", reason)
        raise RuntimeError("second")
except RuntimeError as problem:
    print(repr(problem.__cause__), repr(problem.__context__), problem.__suppress_context__)
try:
    try:
        raise ValueError("again")
    except ValueError as reason:
        print("raise again", reason)
        raise
except ValueError as problem:
    print(repr(problem), problem.__context__)
for wrong in (5, "text", int):
    try:
        raise wrong
    except TypeError as problem:
        print(problem)
