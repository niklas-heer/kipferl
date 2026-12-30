# behaviour: tempfile.mkstemp.returns-descriptor-and-path
import os
import tempfile

descriptor, path = tempfile.mkstemp(suffix=".txt", prefix="part-", dir=".")
print(type(descriptor).__name__, os.path.isabs(path), os.path.basename(path)[:5], path[-4:], len(os.path.basename(path)))
with os.fdopen(descriptor, "w") as file:
    file.write("data")
print(open(path).read(), "%o" % os.stat(path).st_mode)
os.unlink(path)
