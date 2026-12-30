# behaviour: configparser.ExtendedInterpolation.reads-other-sections
# behaviour: configparser.ExtendedInterpolation.reports-bad-references
import configparser


def read(text):
    parser = configparser.ConfigParser(interpolation=configparser.ExtendedInterpolation())
    parser.read_string(text)
    return parser


parser = read("[common]\nhome = /srv\n[web]\nroot = ${common:home}/www\nlogs = ${root}/logs\nprice = $$5\n")
print(parser.items("web"))
for text in ("[a]\nx = ${b:c}", "[a]\nx = ${q}", "[a]\nx = ${b", "[a]\nx = $5", "[a]\nx = ${a:b:c}", "[a]\nx = ${x}"):
    try:
        print(read(text).get("a", "x"))
    except configparser.InterpolationError as error:
        print(type(error).__name__, error.args)
