# behaviour: fileinput.hook_compressed.opens-gzip-files
# profiles: full
# file: a.txt "a1\n"
import fileinput
import gzip
import os

with gzip.open("z.gz", "wt", encoding="utf-8") as file:
    file.write("zip1\nzip2\n")
with fileinput.input(["z.gz", "a.txt"], openhook=fileinput.hook_compressed, encoding="utf-8") as lines:
    print(list(lines))
with fileinput.input(["z.gz"], openhook=fileinput.hook_compressed) as lines:
    print(list(lines))
os.remove("z.gz")
with fileinput.input(["a.txt"], openhook=fileinput.hook_encoded("latin-1")) as lines:
    print(list(lines))
