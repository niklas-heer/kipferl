# behaviour: pwd.getpwuid.finds-the-user-of-a-number
# behaviour: pwd.getpwnam.finds-the-user-of-a-name
# behaviour: pwd.getpwall.lists-the-users
# profiles: full
import os
import pwd

root = pwd.getpwnam("root")
print(root.pw_uid, root.pw_gid, root[0], len(root), root == pwd.getpwuid(0), pwd.getpwuid(0).pw_dir)
print(pwd.getpwuid(os.getuid()), pwd.getpwuid(os.getuid()).pw_name)
print(len(pwd.getpwall()), pwd.getpwall()[0], pwd.getpwall()[-1].pw_name)
for call in (lambda: pwd.getpwuid(987654), lambda: pwd.getpwuid(-2), lambda: pwd.getpwuid("root"), lambda: pwd.getpwnam("no such user"), lambda: pwd.getpwnam(0), lambda: pwd.getpwnam("a\0")):
    try:
        print(call())
    except Exception as error:
        print(type(error).__name__, error.args)
