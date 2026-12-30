# behaviour: glob.glob.expands-patterns
# file: a.py ""
# file: .hidden.py ""
# file: pkg/b.py ""
# file: pkg/sub/c.py ""
import glob

for pattern in ["*.py", "*/*.py", "pkg/", "a.py", "missing", "missing*", ".*", "[!b]*.py"]:
    print(pattern, sorted(glob.glob(pattern)))
print(sorted(glob.glob("**/*.py", recursive=True)), sorted(glob.glob("*", root_dir="pkg")))
