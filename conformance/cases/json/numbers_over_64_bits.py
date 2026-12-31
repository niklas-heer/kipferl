# behaviour: json.loads.reads-a-whole-number-over-64-bits
# known-failure: an int has at most 64 bits, so json.loads raises OverflowError for a larger whole number in the JSON text
# known-signature: OverflowError: integer overflow: the result does not fit in a 64-bit int
# known-about: builtins.int
# known-when: a JSON text has a whole number beyond ±9,223,372,036,854,775,807
import json

print(json.loads('{"big": 12345678901234567890}'))
