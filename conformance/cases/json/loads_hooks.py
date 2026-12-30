# behaviour: json.loads.calls-hooks
import json

text = '{"a": {"b": 1.50, "c": [2, NaN]}, "d": {}}'
print(json.loads(text, object_hook=lambda found: sorted(found)))
print(json.loads(text, object_pairs_hook=lambda pairs: pairs))
print(json.loads(text, object_pairs_hook=lambda pairs: len(pairs), object_hook=len))
print(json.loads(text, parse_float=lambda digits: "f" + digits, parse_int=lambda digits: "i" + digits, parse_constant=lambda name: "c" + name))


class Decoder(json.JSONDecoder):
    def __init__(self, **options):
        super().__init__(object_hook=self.convert, **options)

    def convert(self, found):
        return ("converted", found)


print(json.loads('[{"a": 1}]', cls=Decoder))
decoder = json.JSONDecoder()
print(decoder.raw_decode('{"a": 1} rest'), decoder.raw_decode("xx[1]é", 2), decoder.decode(" [1] "))
try:
    decoder.raw_decode("[1] x", 4)
except json.JSONDecodeError as error:
    print(error)


def refuse(found):
    raise KeyError("refused")


try:
    json.loads("[{}]", object_hook=refuse)
except KeyError as error:
    print(repr(error))
