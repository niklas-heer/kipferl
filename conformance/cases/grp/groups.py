# behaviour: grp.getgrgid.finds-the-group-of-a-number
# behaviour: grp.getgrnam.finds-the-group-of-a-name
# behaviour: grp.getgrall.lists-the-groups
# profiles: full
import grp
import os

root = grp.getgrgid(0)
print(root, root.gr_name, root[2], len(root), root == grp.getgrnam(root.gr_name), grp.getgrgid(os.getgid()).gr_gid == os.getgid())
print(len(grp.getgrall()), grp.getgrall()[0], [group.gr_mem for group in grp.getgrall()])
for call in (lambda: grp.getgrgid(987654), lambda: grp.getgrgid(-2), lambda: grp.getgrgid("root"), lambda: grp.getgrnam("no such group"), lambda: grp.getgrnam(0)):
    try:
        print(call())
    except Exception as error:
        print(type(error).__name__, error.args)
