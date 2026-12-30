# behaviour: collections.deque.keeps-order-in-long-queues
from collections import deque

queue = deque()
total = 0
for number in range(2000):
    queue.append(number)
    if number % 3 == 0:
        total += queue.popleft()
    if number % 7 == 0:
        queue.appendleft(-number)
print(len(queue), total, queue[0], queue[-1], sum(queue))
seen = []
work = deque([1])
while work:
    number = work.popleft()
    seen.append(number)
    if number < 20:
        work.append(number * 2)
        work.append(number * 2 + 1)
print(seen)
try:
    for item in queue:
        queue.append(item)
except RuntimeError as error:
    print(error)
