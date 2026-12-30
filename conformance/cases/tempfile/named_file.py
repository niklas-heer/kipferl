# behaviour: tempfile.NamedTemporaryFile.exists-until-closed
import os
import tempfile

with tempfile.NamedTemporaryFile("w+", suffix=".log", dir=".") as file:
    file.write("one\ntwo\n")
    file.flush()
    print(open(file.name).read(), os.path.exists(file.name))
    file.seek(0)
    print(file.readlines())
print(os.path.exists(file.name))
kept = tempfile.NamedTemporaryFile(delete=False, dir=".")
print(kept.write(b"x"))
kept.close()
print(open(kept.name).read())
os.remove(kept.name)
