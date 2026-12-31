# behaviour: shutil.copyfile.copies-the-content-alone
# file: a.txt "hello"
import os
import shutil

os.chmod("a.txt", 0o600)
print(shutil.copyfile("a.txt", "b.txt"), open("b.txt").read(), oct(os.stat("b.txt").st_mode & 0o777))
os.symlink("a.txt", "link")
print(shutil.copyfile("link", "c.txt"), os.path.islink("c.txt"), shutil.copyfile("link", "d.txt", follow_symlinks=False), os.path.islink("d.txt"))
for source, target in (("a.txt", "a.txt"), ("missing", "x"), ("a.txt", "no/where")):
    try:
        shutil.copyfile(source, target)
    except (OSError, shutil.SameFileError) as error:
        print(type(error).__name__, error)
