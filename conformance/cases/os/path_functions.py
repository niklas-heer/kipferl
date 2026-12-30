# behaviour: os.path.normpath.collapses-dots
# behaviour: os.path.splitext.keeps-leading-dots
# behaviour: os.path.relpath.walks-up
# behaviour: os.path.commonpath.finds-the-shared-directory
import os.path

print([os.path.normpath(path) for path in ["", ".", "a//b/../c/.", "/../a", "//x", "../../b", "a/.."]])
print([os.path.splitext(path) for path in ["a.tar.gz", ".bashrc", "a/.b.c", "x.", "dir.d/file", ""]])
print(os.path.relpath("/a/b/c", "/a/d"), os.path.relpath("/a", "/a"), os.path.relpath("x/y", "x"))
print(os.path.commonpath(["/usr/lib/x", "/usr/lib64", "/usr/lib"]), os.path.commonpath(["a/b", "a/c"]))
try:
    os.path.commonpath(["/a", "b"])
except ValueError as error:
    print(error)
