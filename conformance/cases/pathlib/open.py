# behaviour: pathlib.Path.open.works-as-a-context-manager
from pathlib import Path

path = Path("out.txt")
with path.open("w") as file:
    print("one", file=file)
with path.open("a") as file:
    file.write("two\n")
with path.open() as file:
    print(list(file), file.name)
