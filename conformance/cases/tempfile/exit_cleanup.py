# behaviour: tempfile.TemporaryDirectory.is-removed-at-exit
import os
import tempfile

directory = tempfile.TemporaryDirectory(dir=".")
open(os.path.join(directory.name, "a.txt"), "w").close()
print(len(os.listdir(".")), os.listdir(directory.name))
