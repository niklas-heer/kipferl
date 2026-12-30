# behaviour: time.gmtime.gives-a-tuple
# behaviour: time.localtime.gives-a-tuple
# behaviour: time.struct_time.is-a-tuple
import json
import time

for moment in (time.gmtime(0), time.localtime(86400), time.struct_time((2020, 1, 2, 3, 4, 5, 3, 2, 0))):
    plain = tuple(moment)
    print(isinstance(moment, tuple), json.loads(json.dumps(moment)) == list(plain), moment == plain, hash(moment) == hash(plain))
    print(moment + (1,) == plain + (1,), moment[:6] == plain[:6], len(moment), type(moment[:3]).__name__)
moment = time.gmtime(0)
year, month, day, *rest = moment
print(year, month, day, rest, moment < (1971,), max(moment, time.gmtime(5))[5], moment.index(1, 2), moment.tm_zone)
print("%04d-%02d-%02d" % moment[:3], time.strftime("%Y", moment), time.mktime(moment + ()) == time.mktime(moment))
made = time.struct_time(range(11))
print(made, made.tm_zone, made.tm_gmtoff, time.struct_time(range(9), {"tm_zone": "here"}).tm_zone)
for make in (lambda: time.struct_time((1,)), lambda: time.struct_time(range(12)), lambda: time.struct_time(5), lambda: time.struct_time(range(9), 5)):
    try:
        print(make())
    except TypeError as error:
        print(error)
