# behaviour: json.JSONDecodeError.is-its-own-class
# known-failure: JSONDecodeError is an alias of ValueError without a position
# known-signature: AttributeError: 'type' object has no attribute '__mro__'
# known-about: json.JSONDecodeError
import json

for text in ("", "[1,]", '{"a" 1}', "nope", "[1] 2"):
    try:
        json.loads(text)
    except json.JSONDecodeError as error:
        print(type(error).__name__, type(error).__mro__[1].__name__, error.args, error.msg, error.pos, error.lineno, error.colno)
