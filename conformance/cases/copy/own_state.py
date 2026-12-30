# behaviour: copy.copy.asks-the-object-for-its-state
# behaviour: copy.deepcopy.asks-the-object-for-its-state
# known-failure: copy never calls __getstate__, __setstate__ and __reduce__, and takes all attributes instead, without an error
# known-about: copy.copy, copy.deepcopy
# known-signature: stdout line 1: expected 'asked again asked again', got 'secret secret'
import copy


class Session:
    def __init__(self, user, password):
        self.user = user
        self.password = password

    def __getstate__(self):
        return {"user": self.user}

    def __setstate__(self, state):
        self.user = state["user"]
        self.password = "asked again"


class Counted:
    made = 0

    def __init__(self, name):
        Counted.made += 1
        self.name = name

    def __reduce__(self):
        return Counted, (self.name + "'",)


session = Session("ada", "secret")
print(copy.copy(session).password, copy.deepcopy([session])[0].password)
first = Counted("a")
print(copy.copy(first).name, copy.deepcopy({"key": first})["key"].name, Counted.made)
