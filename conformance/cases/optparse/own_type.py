# behaviour: optparse.Option.own-types
# profiles: full
import copy
from optparse import Option, OptionParser, OptionValueError


def check_pair(option, name, value):
    if "," not in value:
        raise OptionValueError(f"option {name}: invalid pair: {value!r}")
    return value.split(",")


class PairOption(Option):
    TYPES = (*Option.TYPES, "pair")
    TYPE_CHECKER = copy.copy(Option.TYPE_CHECKER)
    TYPE_CHECKER["pair"] = check_pair


parser = OptionParser(option_class=PairOption, prog="tool")
parser.add_option("-p", type="pair")
print(parser.parse_args(["-p", "a,b"])[0].p)
parser.parse_args(["-p", "ab"])
