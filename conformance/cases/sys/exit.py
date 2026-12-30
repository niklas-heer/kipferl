# behaviour: sys.exit.message-goes-to-stderr
import sys

try:
    sys.exit(3)
except SystemExit as error:
    print(error.code, error.args)
print("bye")
sys.exit("fatal: no input")
