# behaviour: tempfile.TemporaryDirectory.removes-itself
import os
import tempfile

with tempfile.TemporaryDirectory(prefix="job-", dir=".") as name:
    print(type(name).__name__, os.path.basename(name)[:4], os.path.isdir(name))
    with open(os.path.join(name, "a.txt"), "w") as file:
        file.write("x")
print(os.path.exists(name), os.listdir("."))
kept = tempfile.TemporaryDirectory(dir=".")
kept.cleanup()
print(os.listdir("."))
