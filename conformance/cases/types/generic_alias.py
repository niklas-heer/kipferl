# behaviour: types.GenericAlias.is-only-the-type-of-an-alias
# behaviour: types.GenericAlias.needs-the-arguments
import types

for value in (int, list, str, None, 5, "text", types.GenericAlias, int | str):
    print(isinstance(value, types.GenericAlias))
print(types.GenericAlias(list, (int,))("ab"), types.GenericAlias(dict, (str, int))(a=1))
try:
    print(types.GenericAlias(list))
except TypeError as error:
    print(type(error).__name__)
