# behaviour: os.path.isabs.by-parameter-name
# behaviour: os.path.isdir.by-parameter-name
# behaviour: os.path.normcase.by-parameter-name
# behaviour: os.path.commonprefix.by-parameter-name
# behaviour: os.path.join.by-parameter-name
# file: folder/file.txt ""
import os.path

for path in "folder", b"folder", "/folder", "folder/file.txt", "missing":
    print(os.path.isabs(s=path), os.path.isdir(s=path), os.path.normcase(s=path))
    print(os.path.isabs(path), os.path.isdir(path), os.path.normcase(path))
print(os.path.commonprefix(m=["/usr/lib", "/usr/local"]), os.path.commonprefix(m=[]))
print(os.path.commonprefix(["ab", "ac"]), os.path.join("folder"), os.path.join("folder", "x"))
print(os.path.join(a="folder"), os.path.join(a=b"folder"))
for arguments, keywords in ((), {}), (("b",), {"a": "folder"}):
    try:
        os.path.join(*arguments, **keywords)
    except TypeError as error:
        print(error)
