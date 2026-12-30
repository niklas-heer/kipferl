# behaviour: builtins.dict.views-cannot-be-copied
import copy

for view in [dict(a=1).keys(), dict(a=1).values(), dict(a=1).items()]:
    for duplicate in [copy.copy, copy.deepcopy]:
        try:
            print(duplicate(view))
        except TypeError as error:
            print(type(error).__name__, error)
