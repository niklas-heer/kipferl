# behaviour: json.loads.keeps-brackets-inside-strings
import json

print(json.loads('["a,]", "b,}", {"c,]": ",]"}]'))
