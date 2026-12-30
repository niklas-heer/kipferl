# behaviour: optparse.OptionParser.callback-gets-the-parser
# profiles: full
from optparse import OptionParser, OptionValueError


def seen(option, name, value, parser, *arguments, **keywords):
    print(option, name, value, arguments, keywords, parser.rargs, parser.largs)
    setattr(parser.values, option.dest, value)


def refuse(option, name, value, parser):
    raise OptionValueError(f"{name} is not allowed after {parser.largs}")


parser = OptionParser(prog="tool")
parser.add_option("--take", action="callback", callback=seen, type="string", dest="taken",
                  callback_args=(1,), callback_kwargs={"z": 2})
parser.add_option("-r", action="callback", callback=refuse)
print(parser.parse_args(["a", "--take", "it", "b"])[0].taken)
parser.parse_args(["a", "-r"])
