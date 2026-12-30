# behaviour: copy.deepcopy.does-not-call-setattr-of-the-class
import copy
import pickle


class Logged:
    def __setattr__(self, name, value):
        print("set", name)
        super().__setattr__(name, value)


item = Logged()
item.values = [1]
for twin in (copy.copy(item), copy.deepcopy(item), pickle.loads(pickle.dumps(item))):
    print(twin.__dict__, twin.values is item.values)
