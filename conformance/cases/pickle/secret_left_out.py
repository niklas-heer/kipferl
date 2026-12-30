# behaviour: pickle.dumps.leaves-out-what-the-object-leaves-out
# behaviour: pickle.dump.leaves-out-what-the-object-leaves-out
import copy
import io
import pickle

SECRET = "hunter2-long-secret"


class ByState:
    def __init__(self):
        self.user = "ada"
        self.password = SECRET

    def __getstate__(self):
        state = self.__dict__.copy()
        del state["password"]
        return state


class ByStateAndSlots:
    __slots__ = ("user", "password")

    def __init__(self):
        self.user = "ada"
        self.password = SECRET

    def __getstate__(self):
        return None, {"user": self.user}


class ByReduce:
    def __init__(self, user="ada"):
        self.user = user
        self.password = SECRET

    def __reduce__(self):
        return object.__new__, (ByReduce,), {"user": self.user}


class ByReduceEx(ByState):
    def __reduce_ex__(self, protocol):
        return object.__new__, (ByReduceEx,), {"user": self.user}


class Config(dict):
    def __init__(self):
        super().__init__(user="ada")
        self.password = SECRET

    def __getstate__(self):
        return None


class LoginFailed(Exception):
    def __init__(self, user):
        super().__init__(user)
        self.password = SECRET

    def __reduce__(self):
        return type(self), self.args


class Child(ByState):
    pass


for kind in (ByState, ByStateAndSlots, ByReduce, ByReduceEx, Config, LoginFailed, Child):
    found = []
    value = kind("ada") if kind is LoginFailed else kind()
    for protocol in range(6):
        file = io.BytesIO()
        pickle.dump({"nested": [value]}, file, protocol)
        for data in (pickle.dumps(value, protocol), pickle.dumps((value, [value]), protocol), file.getvalue()):
            found.append(SECRET.encode() in data or b"password" in data)
            pickle.loads(data)
    print(kind.__name__, len(found), any(found))

for kind in (ByState, ByReduce, ByReduceEx, Config, Child):
    for copied in (copy.copy(kind()), copy.deepcopy([kind()])[0], pickle.loads(pickle.dumps(kind()))):
        print(kind.__name__, sorted(copied.__dict__))
