# behaviour: os.wait.no-child
# behaviour: os.waitpid.no-child
# behaviour: os.closerange.closes-and-ignores-the-rest
# behaviour: os.times.five-numbers
import os

for wait in (os.wait, lambda: os.waitpid(-1, 0)):
    try:
        wait()
    except ChildProcessError as error:
        print(type(error).__name__, error.args)

low, high = sorted(os.pipe())
print(os.closerange(high, high + 5))
for descriptor in (low, high):
    try:
        os.fstat(descriptor)
        print("open")
    except OSError as error:
        print(error.args)

times = os.times()
print(len(times), [type(number).__name__ for number in times], times.user == times[0], times.elapsed == times[4])
