# behaviour: json.JSONDecodeError.describes-the-position
import json

for text in ("", " ", "[1,]", "[1 2]", "[", "[1", '{"a" 1}', '{"a": }', '{"a": 1,}', "{a: 1}", "{'a': 1}", '{"a": 1', "nope", "nul", "[1] 2",
             '"abc', '"a\nb"', '"\\x"', '"\\u12"', '"\\u12g4"', "01", "1.", "-", "+1", ".5", "\n\n  [1,\n   x]", "é x", '["é", x]', "]", ","):
    try:
        print(repr(text), json.loads(text))
    except json.JSONDecodeError as error:
        print(repr(text), "|", error, "|", error.msg, error.pos, error.lineno, error.colno, error.doc == text)
print(issubclass(json.JSONDecodeError, ValueError), json.decoder.JSONDecodeError is json.JSONDecodeError)
print(json.loads('"a\nb"', strict=False) == "a\nb")
for value in (None, 1, ["[]"]):
    try:
        json.loads(value)
    except TypeError as error:
        print(error)
