# behaviour: collections.deque.works-at-both-ends
from collections import deque

queue = deque([1, 2, 3])
queue.append(4)
queue.appendleft(0)
print(queue, queue.pop(), queue.popleft(), queue, len(queue), queue[0], queue[-1], 2 in queue)
queue.extend("ab")
queue.extendleft("xy")
print(queue, list(queue), list(reversed(queue)))
queue.rotate(2)
print(queue)
queue.rotate(-3)
print(queue, queue.index(2), queue.count("a"))
queue.remove("a")
queue.insert(1, "new")
queue[0] = "first"
del queue[2]
print(queue, queue == deque(list(queue)), queue == list(queue), queue + deque([9]), deque([1, 2]) * 2)
last = deque(maxlen=3)
for number in range(5):
    last.append(number)
print(last, last.maxlen, last.copy())
last.appendleft("left")
print(last, bool(deque()), deque("abc") < deque("abd"))
queue.reverse()
print(queue)
queue.clear()
print(queue)
for action in (queue.pop, queue.popleft, lambda: queue[0]):
    try:
        action()
    except IndexError as error:
        print(error)
try:
    queue.remove(5)
except ValueError as error:
    print(error)
