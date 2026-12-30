# behaviour: optparse.OptionParser.message-of-each-mistake
# profiles: full
from optparse import OptionParser


class Quiet(OptionParser):
    def error(self, msg):
        raise RuntimeError(msg)


for arguments in (
    ["-n", "x"],
    ["--ratio", "q"],
    ["--mode", "mid"],
    ["-p", "1"],
    ["-n"],
    ["--nope"],
    ["--ver"],
    ["--verbose=1"],
    ["-x"],
):
    parser = Quiet(prog="tool")
    parser.add_option("-n", type="int")
    parser.add_option("--ratio", type="float")
    parser.add_option("--mode", type="choice", choices=["fast", "slow"])
    parser.add_option("-p", nargs=2)
    parser.add_option("--verbose", action="store_true")
    parser.add_option("--verify", action="store_true")
    try:
        print(parser.parse_args(arguments))
    except RuntimeError as error:
        print(type(error).__name__, error.args)
