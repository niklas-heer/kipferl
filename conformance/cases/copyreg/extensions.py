# behaviour: copyreg.add_extension.writes-a-number-for-a-name
# behaviour: copyreg.remove_extension.forgets-a-number
import copyreg
import pickle


class First:
    pass


class Second:
    pass


copyreg.add_extension("__main__", "First", 7)
copyreg.add_extension("__main__", "First", 7)
copyreg.add_extension("__main__", "Second", 300)
for protocol in range(6):
    data = pickle.dumps([First, Second, First], protocol)
    print(protocol, data, pickle.loads(data) == [First, Second, First])
data = pickle.dumps(First, 2)
for action in (lambda: copyreg.add_extension("__main__", "First", 8), lambda: copyreg.add_extension("a", "b", 7),
               lambda: copyreg.add_extension("a", "b", 0), lambda: copyreg.remove_extension("a", "b", 7)):
    try:
        action()
    except ValueError as error:
        print(error)
copyreg.remove_extension("__main__", "First", 7)
copyreg.clear_extension_cache()
try:
    pickle.loads(data)
except ValueError as error:
    print(error)
