# behaviour: pickle.dumps.keeps-the-parameters-of-generic-aliases
# known-failure: list[int], typing.List[int] and Callable[...] give the class without the parameters
# known-signature: stdout line 1: expected 'list[int]', got "<class 'list'>"
# known-about: typing.List,typing.Dict,typing.Callable
# known-when: the program prints or inspects such a type while it runs
import pickle
import typing

for alias in [list[int], dict[str, int], typing.List[int], typing.Dict[str, int], typing.Callable[[int], str]]:
    print(pickle.loads(pickle.dumps(alias)))
