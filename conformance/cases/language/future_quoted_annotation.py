# behaviour: __future__.annotations.shows-quoted-text-with-single-quotes
# known-failure: with the future statement, an annotation in double quotes keeps them, and CPython shows single quotes
# known-signature: stdout line 1: expected '1 {\'value\': "\'Text\'", \'return\': \'None\'}', got '1 {\'value\': \'"Text"\', \'return\': \'None\'}'
# known-when: the program reads __annotations__ and a type stands in double quotes
from __future__ import annotations


def show(value: "Text") -> None:
    return value


print(show(1), show.__annotations__)
