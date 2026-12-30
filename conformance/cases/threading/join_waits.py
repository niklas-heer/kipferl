# behaviour: threading.Thread.join.waits-for-the-result
# known-failure: the threading module does not exist
# known-signature: ModuleNotFoundError: No module named 'threading'
import threading
import time

found = []


def work(value):
    time.sleep(0.05 * (3 - value))
    found.append(value * 2)


threads = [threading.Thread(target=work, args=(value,)) for value in range(3)]
for thread in threads:
    thread.start()
for thread in threads:
    print(thread.join(), thread.is_alive())
print(found)
