# behaviour: pathlib.PurePath.parents.is-a-sequence
from pathlib import PurePosixPath

parents = PurePosixPath("/a/b/c").parents
print(len(parents), parents[0], parents[-1], [str(path) for path in parents], parents[:2])
print([str(path) for path in PurePosixPath("a/b").parents])
try:
    parents[3]
except IndexError as error:
    print(type(error).__name__, error.args)
