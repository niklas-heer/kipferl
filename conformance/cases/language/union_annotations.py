# behaviour: syntax.AnnAssign.union-with-none
# behaviour: syntax.FunctionDef.union-with-none-in-annotations
class Node:
    value: int | None = None
    parent: "None | Node" = None


def first(items: list | tuple | None, default: None | int = 0) -> int | None:
    result: None | int = default
    if items:
        result = items[0]
    return result


print(first([3, 4]), first(None), first((), None), Node.__annotations__["value"], first.__annotations__)
