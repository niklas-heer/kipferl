# behaviour: signal.Handlers.finds-its-members
# behaviour: signal.getsignal.gives-a-member-that-can-be-copied-and-pickled
import copy
import pickle
import signal

print(repr(signal.Handlers.SIG_IGN), signal.Handlers(0) is signal.SIG_DFL, signal.Handlers(signal.SIG_IGN) is signal.SIG_IGN)
try:
    signal.Handlers(9)
except ValueError as error:
    print(error)
print(type(signal.getsignal(signal.SIGTERM)).__name__)
for member in (signal.Signals.SIGTERM, signal.SIG_IGN):
    print(copy.copy(member) is member, copy.deepcopy(member) is member)
    print([pickle.loads(pickle.dumps(member, protocol)) is member for protocol in range(6)])
print(pickle.loads(pickle.dumps(signal.Signals)) is signal.Signals)
