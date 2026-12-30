# behaviour: pickle.dumps.a-list-that-contains-itself
import pickle

items = [1]
items.append(items)
copy = pickle.loads(pickle.dumps(items))
print(copy[0], copy[1] is copy, copy is items)
