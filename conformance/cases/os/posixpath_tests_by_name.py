# behaviour: posixpath.isabs.by-parameter-name
# behaviour: posixpath.isdir.by-parameter-name
# behaviour: posixpath.normcase.by-parameter-name
# behaviour: posixpath.commonprefix.by-parameter-name
# behaviour: posixpath.join.by-parameter-name
# file: folder/file.txt ""
import posixpath

for path in "folder", "/folder", b"folder/file.txt":
    print(posixpath.isabs(s=path), posixpath.isdir(s=path), posixpath.normcase(s=path))
    print(posixpath.isabs(path), posixpath.isdir(path), posixpath.normcase(path))
print(posixpath.commonprefix(m=["/usr/lib", "/usr/local"]), posixpath.commonprefix(["ab", "ac"]))
print(posixpath.join(a="folder"), posixpath.join("folder"), posixpath.join("folder", "file.txt"))
