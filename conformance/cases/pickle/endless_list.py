# behaviour: pickle.dumps.a-list-that-contains-itself
# known-failure: a list that contains itself cannot be pickled and raises RecursionError
# known-signature: RecursionError: maximum recursion depth exceeded while pickling an object
import pickle

items = [1]
items.append(items)
copy = pickle.loads(pickle.dumps(items))
print(copy[0], copy[1] is copy, copy is items)
