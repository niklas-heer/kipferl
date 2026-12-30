# behaviour: typing.get_type_hints.of-typed-dictionaries
import typing


class Tree(typing.TypedDict, total=False):
    value: int
    left: "Tree"
    note: None


Movie = typing.TypedDict("Movie", {"title": "str", "next": "Movie"})
for kind in Tree, Movie:
    print(kind, kind.__module__, kind.__annotations__)
    print(typing.get_type_hints(kind))
print(sorted(Tree.__optional_keys__), Tree.__required_keys__, type(Tree(value=1)))
