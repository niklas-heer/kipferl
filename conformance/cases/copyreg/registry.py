# behaviour: copyreg.pickle.registers-a-function-for-a-class
# behaviour: copyreg.constructor.checks-that-it-can-be-called
# behaviour: copyreg.dispatch_table.has-the-registered-functions
import copy
import copyreg
import pickle


class Point:
    def __init__(self, x):
        self.x = x


class Child(Point):
    pass


def reduce_point(point):
    return Point, (point.x + 1,)


print(Point in copyreg.dispatch_table)
copyreg.pickle(Point, reduce_point, Point)
print(copyreg.dispatch_table[Point] is reduce_point)
for value in (Point(1), Child(1)):
    print(type(value).__name__, copy.copy(value).x, copy.deepcopy(value).x,
          [pickle.loads(pickle.dumps(value, protocol)).x for protocol in range(6)])
del copyreg.dispatch_table[Point]
print(copy.copy(Point(1)).x)

copyreg.constructor(len)
for action in (lambda: copyreg.pickle(Point, 5), lambda: copyreg.pickle(Point, reduce_point, 5), lambda: copyreg.constructor(5)):
    try:
        action()
    except TypeError as error:
        print(error)
copyreg.dispatch_table.pop(Point)
