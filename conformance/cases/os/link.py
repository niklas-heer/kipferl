# behaviour: os.link.of-a-symbolic-link
# targets: linux
# Linux links the link itself unless a folder descriptor is given; macOS follows it.
import os
import pathlib
import sys

with open("file", "w") as stream:
    stream.write("text")
os.mkdir("folder")
os.symlink("file", "link")
os.symlink("missing", "broken")
here = os.open(".", os.O_RDONLY)
folder = os.open("folder", os.O_RDONLY)


def show(label, target, source="link", **options):
    try:
        os.link(source, target, **options)
    except OSError as error:
        print(label, type(error).__name__, error)
        return
    print(label, os.path.islink(target), os.lstat(target).st_ino == os.lstat(source).st_ino)
    os.unlink(target)


show("default", "new")
show("follow", "new", follow_symlinks=True)
show("no follow", "new", follow_symlinks=False)
show("broken", "new", "broken")
show("broken, follow", "new", "broken", follow_symlinks=True)
show("broken, no follow", "new", "broken", follow_symlinks=False)
show("file", "new", "file")
show("exists", "file")
for options in {}, {"follow_symlinks": True}, {"follow_symlinks": False}:
    print(options)
    show("source folder", "new", src_dir_fd=here, **options)
    show("target folder", "new", dst_dir_fd=here, **options)
    show("both folders", "new", src_dir_fd=here, dst_dir_fd=here, **options)
    show("broken", "new", "broken", src_dir_fd=here, **options)
    os.link("link", "inside", src_dir_fd=here, dst_dir_fd=folder, **options)
    print(os.path.islink("folder/inside"))
    os.unlink("folder/inside")
print(pathlib.Path("path").hardlink_to("link"), os.path.islink("path"))
pathlib.Path("other").hardlink_to(pathlib.Path("broken"))
print(os.readlink("other"))
try:
    pathlib.Path("path").hardlink_to("file")
except OSError as error:
    print(type(error).__name__, error)
os.close(here)
os.close(folder)
