# behaviour: getopt.getopt.short-and-long-options
# profiles: full
import getopt

SHORT, LONG = "abc:d:", ["alpha", "alphabet", "beta=", "gamma"]
for arguments in (
    ["-a", "-b", "-cfoo", "-d", "bar", "a1", "-a"],
    ["-abc", "x"],
    ["-ac", "-b"],
    ["--alpha", "--beta=1", "--beta", "-x", "rest"],
    ["--be=x=y", "--gam", "--beta="],
    ["-a", "--", "-b"],
    ["-a", "-", "-b"],
    [],
):
    print(getopt.getopt(arguments, SHORT, LONG))
print(getopt.getopt(["--x", "1"], "", "x="), getopt.getopt(("-a", "x"), "a"))
