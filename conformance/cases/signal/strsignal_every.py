# behaviour: signal.strsignal.every-signal-of-linux
import signal

for number in range(1, 65):
    print(number, signal.strsignal(number))
for number in (0, 65, -1):
    try:
        signal.strsignal(number)
    except ValueError as error:
        print(number, error)
