# behaviour: json.loads.reads-every-value
# known-failure: large floats print without an exponent, and bytes() cannot convert a str
# known-signature: TypeError: bytes() argument must be a list or tuple
import json

for text in ("null", "true", "false", "0", "-0", "-12", "1.5", "-0.0", "1e3", "1E-2", "12345678901234567.0", '""', '"\\u00e9\\n\\/\\ud83d\\ude00"',
             "[]", "{}", " [ 1 , 2 ] ", '{"a": {"b": [1, {"c": null}]}}', "NaN", "Infinity", "-Infinity", '{"a": 1, "a": 2}', "1e400",
             "\n\t[1]\r\n", '["a,]", "b,}", {"c,]": ",]"}]'):
    value = json.loads(text)
    print(type(value).__name__, repr(value))
print(json.loads(b'{"a": "\xc3\xa9"}'), json.loads(bytearray(b"[1]")))
