# behaviour: pathlib.PurePath.relative_to.removes-the-prefix
# behaviour: pathlib.PurePath.is_relative_to.compares-whole-parts
from pathlib import PurePosixPath

path = PurePosixPath("/srv/www/site")
print(path.relative_to("/srv"), path.relative_to(path), path.relative_to("/srv/db", walk_up=True))
print(path.is_relative_to("/srv"), path.is_relative_to("/sr"), path.is_relative_to("srv"))
try:
    path.relative_to("/etc")
except ValueError as error:
    print(error)
