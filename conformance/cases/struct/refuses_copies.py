# behaviour: struct.Struct.refuses-copies-and-pickles
import copy
import pickle
import struct

pair = struct.Struct("<ii")
for protocol in range(6):
    try:
        pickle.dumps(pair, protocol)
    except TypeError as error:
        print(protocol, error)
for make_copy in (copy.copy, copy.deepcopy):
    try:
        make_copy(pair)
    except TypeError as error:
        print(error)
print(pickle.loads(pickle.dumps(pair.size)), pickle.loads(pickle.dumps(struct.Struct)) is struct.Struct)
