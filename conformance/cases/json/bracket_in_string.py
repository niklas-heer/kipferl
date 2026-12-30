# behaviour: json.loads.keeps-brackets-inside-strings
# known-failure: the parser treats ',]' inside a string as a trailing comma
# known-signature: ValueError: Invalid JSON
import json

print(json.loads('["a,]", "b,}", {"c,]": ",]"}]'))
