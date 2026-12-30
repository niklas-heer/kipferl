# behaviour: pickle.dumps.stores-functions-by-name
# known-failure: functions are stored with their memory address, so pickle.loads fails and the data changes with every run
# known-signature: ImportError: cannot find type 'nativefunc'
import pickle

for value in (len, [len, abs], str.upper):
    print(pickle.loads(pickle.dumps(value)) == value)
print(b"builtins" in pickle.dumps(len), b"len" in pickle.dumps(len))
