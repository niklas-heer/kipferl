# behaviour: pickle.dumps.keeps-the-form-of-typing-unions
# known-failure: typing.Union and typing.Optional give a union like int | str
# known-signature: stdout line 1: expected 'typing.Union[int, str] _UnionGenericAlias', got 'int | str UnionType'
# known-about: typing.Union,typing.Optional
# known-when: the program prints or inspects such a type while it runs
import pickle
import typing

for union in [typing.Union[int, str], typing.Optional[int]]:
    print(pickle.loads(pickle.dumps(union)), type(pickle.loads(pickle.dumps(union))).__name__)
