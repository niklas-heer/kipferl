# behaviour: tomllib.loads.reads-a-float-beyond-the-range-as-infinity
# profiles: full
# known-failure: a float beyond the range is an error, CPython reads it as infinity
# known-signature: tomllib.TOMLDecodeError: invalid TOML: TOML parse error at line 1, column 5
# known-when: a document has a float that is too large for 64 bits, such as 1e999 or -1e999
import tomllib

print(tomllib.loads("a = 1e999\nb = -1e999"), tomllib.loads("a = 1e999", parse_float=str))
