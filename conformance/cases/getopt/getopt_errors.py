# behaviour: getopt.GetoptError.message-and-option
# profiles: full
import getopt

LONG = ["alpha", "alphabet", "beta="]
for arguments in (["-c"], ["-x"], ["-ax"], ["--al"], ["--beta"], ["--alpha=1"], ["--nope"], ["-:"]):
    try:
        print(getopt.getopt(arguments, "abc:", LONG))
    except getopt.GetoptError as error:
        print(type(error).__name__, error, repr(error.msg), repr(error.opt), error.args)
print(getopt.error is getopt.GetoptError, issubclass(getopt.GetoptError, Exception))
