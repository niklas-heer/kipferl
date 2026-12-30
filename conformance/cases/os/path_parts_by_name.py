# behaviour: os.path.basename.by-parameter-name
# behaviour: os.path.dirname.by-parameter-name
# behaviour: os.path.split.by-parameter-name
# behaviour: os.path.splitdrive.by-parameter-name
# behaviour: os.path.splitext.by-parameter-name
# behaviour: os.path.splitroot.by-parameter-name
import os.path
import pathlib

for path in "/a//b.tar.gz", b"x/y.z", "", pathlib.Path("one/two.txt"), 5:
    try:
        print(os.path.basename(p=path), os.path.dirname(p=path), os.path.split(p=path))
        print(os.path.basename(path), os.path.dirname(path), os.path.split(path))
        print(os.path.splitdrive(path), os.path.splitext(path), os.path.splitroot(path))
        print(os.path.splitdrive(p=path), os.path.splitext(p=path), os.path.splitroot(p=path))
    except TypeError as error:
        print(error)
for function in os.path.basename, os.path.split:
    try:
        function()
    except TypeError as error:
        print(error)
