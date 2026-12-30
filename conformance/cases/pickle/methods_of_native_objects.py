# behaviour: pickle.dumps.of-methods-of-built-in-objects
import collections
import pickle
import random

print(pickle.loads(pickle.dumps(dict.fromkeys))("ab"), pickle.loads(pickle.dumps(bytes.fromhex))("2020"))
print(pickle.loads(pickle.dumps(str.maketrans))("a", "b"), pickle.loads(pickle.dumps([1, 2].count))(2))
for protocol in range(6):
    numbers = pickle.loads(pickle.dumps(random.random, protocol))
    print(protocol, numbers.__name__, type(numbers.__self__).__name__, numbers() == numbers.__self__.random())
    print(pickle.loads(pickle.dumps(dict.fromkeys, protocol)).__name__)
