# behaviour: getopt.error.is-another-name-of-the-exception
# profiles: full
import getopt

for words, short, long in ((["-x"], "a", []), (["-a"], "a:", []), (["--na=1"], "", ["name", "nature"]), (["--quiet=1"], "", ["quiet"]), (["--size"], "", ["size="])):
    try:
        getopt.getopt(words, short, long)
    except getopt.error as problem:
        print(type(problem).__name__, problem, repr(problem.opt), problem.msg)
print(getopt.error is getopt.GetoptError)
