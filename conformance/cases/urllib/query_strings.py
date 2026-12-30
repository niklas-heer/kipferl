# behaviour: urllib.parse.parse_qs.collects-repeated-names
# behaviour: urllib.parse.parse_qsl.honours-its-options
from urllib.parse import parse_qs, parse_qsl

print(parse_qs("a=1&b=2&a=%C3%A4+x&empty=&flag"), parse_qs(""))
print(parse_qsl("a=1&empty=&flag&&b=x=y", keep_blank_values=True), parse_qsl("a=1;b=2", separator=";"))
print(parse_qsl(b"a=%ff&b=1+2"), parse_qsl("a=%E4", encoding="latin-1"), parse_qsl("a=%E4"))
for text, options in (("a", {"strict_parsing": True}), ("a=1&b=2&c=3", {"max_num_fields": 2}), ("a=1", {"separator": ""})):
    try:
        print(parse_qsl(text, **options))
    except ValueError as error:
        print(type(error).__name__, error.args)
