# behaviour: pickle.dumps.checks-the-protocol
# behaviour: pickle.dumps.needs-protocol-5-for-a-buffer-callback
# behaviour: pickle.loads.checks-its-arguments
import pickle

value = {"a": [1, (2, b"x")], "b": None}
print(pickle.HIGHEST_PROTOCOL, pickle.DEFAULT_PROTOCOL)
for arguments in (
    {}, {"protocol": None}, {"protocol": 0}, {"protocol": 5}, {"protocol": -1}, {"protocol": 6}, {"protocol": "5"}, {"fix_imports": False},
    {"buffer_callback": None}, {"buffer_callback": print}, {"protocol": 5, "buffer_callback": print}, {"protocol": 4, "buffer_callback": print},
):
    try:
        print(arguments.keys() - {"none"} == set(arguments), pickle.loads(pickle.dumps(obj=value, **arguments)) == value)
    except ValueError as error:
        print(error)
    except TypeError as error:
        print(type(error).__name__)
print(pickle.loads(pickle.dumps(value, 2)) == value)
data = pickle.dumps(value)
for arguments in (
    {"fix_imports": False}, {"encoding": "latin-1"}, {"encoding": 5}, {"errors": "ignore"}, {"errors": None}, {"buffers": []}, {"buffers": None}, {"buffers": 5},
):
    try:
        print(pickle.loads(data, **arguments) == value)
    except TypeError as error:
        print(error)
