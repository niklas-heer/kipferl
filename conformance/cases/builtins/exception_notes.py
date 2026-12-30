# behaviour: builtins.BaseException.add_note.collects-the-notes-in-a-list
# behaviour: builtins.BaseException.with_traceback.gives-the-exception
class Failure(Exception):
    pass


for error in (ValueError("a"), KeyError(), Failure("mine", 2), OSError(2, "gone")):
    print(error.add_note("one"), error.add_note("two\nthree"), error.__notes__)
    print(str(error), error.args, error.with_traceback(None) is error)
    for call in (lambda: error.add_note(5), lambda: error.add_note(None), lambda: error.with_traceback(5)):
        try:
            print(call())
        except TypeError as problem:
            print(problem)
error = ValueError("b")
error.__notes__ = 5
try:
    error.add_note("x")
except TypeError as problem:
    print(problem)
try:
    try:
        int("x")
    except ValueError as inner:
        inner.add_note("while reading")
        raise
except ValueError as outer:
    print(outer, outer.__notes__)
try:
    raise Failure("again").with_traceback(None)
except Failure as failure:
    print(repr(failure))
