# behaviour: pickle.dumps.names-a-method-by-its-class
import pickle
import re

# A variable with the function must not become its name in the data.
get = dict.get
join = str.join
make = "".maketrans
upper = str.upper
new = object.__new__
match = re.match

for function in (get, join, make, upper, new, match, len):
    for protocol in range(6):
        data = pickle.dumps(function, protocol)
        print(protocol, b"__main__" in data, pickle.loads(data) == function)
print(match.__name__, match.__qualname__, re.compile("a").match.__name__)
