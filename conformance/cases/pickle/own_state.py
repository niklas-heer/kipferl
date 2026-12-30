# behaviour: pickle.dumps.asks-the-object-for-its-state
# behaviour: pickle.loads.gives-the-state-to-the-object
import pickle


class Session:
    def __init__(self, user, password):
        self.user = user
        self.password = password

    def __getstate__(self):
        return {"user": self.user}

    def __setstate__(self, state):
        self.user = state["user"]
        self.password = "asked again"


class Point:
    def __init__(self, x):
        self.x = x

    def __reduce__(self):
        return Point, (self.x + 1,)


written = pickle.dumps(Session("ada", "secret"))
print(b"secret" in written, pickle.loads(written).password)
print(pickle.loads(pickle.dumps([Point(1)]))[0].x)
