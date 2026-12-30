# behaviour: pickle.dumps.stores-functions-by-name
import pickle

for value in (len, [len, abs], str.upper):
    print(pickle.loads(pickle.dumps(value)) == value)
print(b"builtins" in pickle.dumps(len), b"len" in pickle.dumps(len))
