# behaviour: re.fullmatch.remembers-a-group-from-an-abandoned-attempt
# known-failure: a condition inside its own group never sees a group end that CPython left behind when it went back
# known-signature: stdout line 1: expected "((|b)b?(?(1)bb|)) <re.Match object; span=(0, 4), match='bbbb'>", got '((|b)b?(?(1)bb|)) None'
# known-when: a pattern has a condition inside the group that it asks for, such as (?(1)a|b) inside group 1
import re

# The condition asks for group 1 before group 1 has ended. CPython first tries to
# end the group early, goes back, and still sees that end. Without the inner
# group it does not.
for pattern in (r"((|b)b?(?(1)bb|))", r"(b?(?(1)bb|))"):
    print(pattern, re.fullmatch(pattern, "bbbb"))
