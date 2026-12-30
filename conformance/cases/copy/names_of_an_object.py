# behaviour: copy.copy.copies-the-dict-of-an-object
import copy


class Settings:
    def __init__(self):
        self.paths = ["a"]


settings = Settings()
shallow, deep = copy.copy(settings.__dict__), copy.deepcopy(settings.__dict__)
shallow["added"] = 1
deep["paths"].append("b")
print(shallow, deep, settings.__dict__, type(shallow).__name__, shallow["paths"] is settings.paths)
