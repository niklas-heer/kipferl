# behaviour: signal.Signals.names-a-number
import signal

print(signal.Signals(15).name, repr(signal.Signals(2)), signal.Signals(9).value, signal.Signals["SIGHUP"].value)
try:
    signal.Signals(4000)
except ValueError as error:
    print(error)
