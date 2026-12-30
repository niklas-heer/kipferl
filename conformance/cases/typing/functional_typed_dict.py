# behaviour: typing.TypedDict.made-by-a-call
from typing import NotRequired, Required, TypedDict

Movie = TypedDict("Movie", {"title": str, "class": int, "next": "Movie", "note": None})
print(Movie.__name__, Movie.__total__)
print(list(Movie.__annotations__), Movie.__annotations__["class"], Movie.__annotations__["note"])
print(type(Movie.__annotations__["next"]).__name__, Movie.__annotations__["next"].__forward_arg__)
print(sorted(Movie.__required_keys__), sorted(Movie.__optional_keys__))
film = Movie(title="Up", note=None)
print(film, type(film), Movie({"title": "Up"}), Movie())

Options = TypedDict("Options", {"a": int, "b": Required[int], "c": NotRequired[str]}, total=False)
print(Options.__total__, sorted(Options.__required_keys__), sorted(Options.__optional_keys__))


class Named(Movie, total=False):
    name: str
    title: str


print(Named.__total__, sorted(Named.__required_keys__), sorted(Named.__optional_keys__))
print(TypedDict("Empty", {}).__annotations__, TypedDict("Empty", {})(x=1))
for arguments, keywords in ((), {}), (("A", {"x": int}), {"y": int}), (("A", {"x": (1, 2)}), {}), (("A", {}, 3), {}):
    try:
        TypedDict(*arguments, **keywords)
    except TypeError as error:
        print(error)
