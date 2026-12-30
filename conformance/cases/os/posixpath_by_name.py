# behaviour: posixpath.basename.by-parameter-name
# behaviour: posixpath.dirname.by-parameter-name
# behaviour: posixpath.split.by-parameter-name
# behaviour: posixpath.splitdrive.by-parameter-name
# behaviour: posixpath.splitext.by-parameter-name
# behaviour: posixpath.splitroot.by-parameter-name
import posixpath

for path in "/a//b.tar.gz", b"x/y.z", "":
    print(posixpath.basename(p=path), posixpath.dirname(p=path), posixpath.split(p=path))
    print(posixpath.splitdrive(p=path), posixpath.splitext(p=path), posixpath.splitroot(p=path))
    print(posixpath.basename(path), posixpath.dirname(path), posixpath.split(path))
    print(posixpath.splitdrive(path), posixpath.splitext(path), posixpath.splitroot(path))
