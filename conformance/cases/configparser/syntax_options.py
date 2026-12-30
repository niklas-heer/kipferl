# behaviour: configparser.ConfigParser.reads-comments-and-continued-lines
# behaviour: configparser.ConfigParser.takes-other-delimiters-and-prefixes
# behaviour: configparser.ConfigParser.can-keep-the-case-of-options
import configparser


def read(text, **options):
    parser = configparser.ConfigParser(**options)
    parser.read_string(text)
    return {name: dict(parser[name]) for name in parser.sections()}


text = "# top\n[a b]\nkey = one ; not a comment\n    two\n\n    three\n; note\nurl: x=y\nempty =\n  [c]\nz=1\n"
print(read(text))
print(read(text, inline_comment_prefixes=(";",)))
print(read("[a]\nkey => 1\nother -> 2 = 3\n", delimiters=("=>", "->")))
print(read("[a]\nflag\nkey = 1\n", allow_no_value=True))
print(read("[a]\nkey = 1\n  2\n\nb = 3\n", empty_lines_in_values=False))
print(read("[a]\n// note\nkey = 1\n", comment_prefixes=("//",)))
print(read("[common]\nx = 1\n[a]\n", default_section="common"))
keeping = configparser.ConfigParser()
keeping.optionxform = str
keeping.read_string("[a]\nKey = 1\nkey = 2\n")
print(dict(keeping["a"]))
