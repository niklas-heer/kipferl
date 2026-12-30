# behaviour: signal.default_int_handler.raises-keyboard-interrupt
import os
import signal

try:
    os.kill(os.getpid(), signal.SIGINT)
    print("not reached")
except KeyboardInterrupt as error:
    print(type(error).__name__, error.args)
print(signal.getsignal(signal.SIGINT) is signal.default_int_handler)
