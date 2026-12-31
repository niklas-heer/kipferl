# behaviour: syntax.Assert.raises-with-the-message
# behaviour: syntax.Assert.makes-the-message-only-on-failure
def message():
    print("message made")
    return ["any", "object"]


def check(value):
    assert value, message()
    return "passed"


print(check(1))
for wrong in (0, "", None, []):
    try:
        check(wrong)
    except AssertionError as error:
        print(repr(error), error.args)
try:
    assert 1 == 2
except AssertionError as error:
    print(repr(error), str(error) == "")
