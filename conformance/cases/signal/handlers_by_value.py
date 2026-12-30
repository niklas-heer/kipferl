# behaviour: signal.Handlers.finds-a-member-by-its-value
# behaviour: signal.Handlers.rejects-other-values
import signal

print(signal.Handlers(0) is signal.SIG_DFL, repr(signal.Handlers(1)))
print(signal.Handlers(signal.SIG_IGN) is signal.SIG_IGN)
print(signal.Handlers(0).name, signal.Handlers(1).value)
for value in (5, -1, "SIG_DFL", None):
    try:
        signal.Handlers(value)
    except ValueError as error:
        print(error)
try:
    signal.Handlers(0, 1)
except ValueError as error:
    print(error)
