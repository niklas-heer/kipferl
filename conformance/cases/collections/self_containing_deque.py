# behaviour: collections.deque.self-containing-repr
from collections import deque

queue = deque([1])
queue.append(queue)
print(repr(queue))
values = [queue]
queue.append(values)
print(repr(values))
print(repr(queue))
