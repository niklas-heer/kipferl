# behaviour: getopt.gnu_getopt.options-after-arguments
# profiles: full
import getopt
import os

print(getopt.gnu_getopt(["a", "-b", "--size=3", "c", "-o", "x"], "bo:", ["size="]))
print(getopt.gnu_getopt(["a", "-b", "--", "-b", "d"], "b"), getopt.gnu_getopt(["-", "-b"], "b"))
print(getopt.gnu_getopt(["a", "-b"], "+b"), getopt.gnu_getopt(["-b", "a", "-b"], "+b"))
os.environ["POSIXLY_CORRECT"] = "1"
print(getopt.gnu_getopt(["a", "-b"], "b"))
