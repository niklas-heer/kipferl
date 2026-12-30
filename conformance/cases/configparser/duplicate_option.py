# behaviour: configparser.ConfigParser.read_string.rejects-a-repeated-option
# behaviour: configparser.ConfigParser.accepts-repeats-when-not-strict
import configparser

parser = configparser.ConfigParser()
try:
    parser.read_string("[web]\nport = 80\nPort = 443\n")
except configparser.DuplicateOptionError as error:
    print(type(error).__name__, error)
    print(error.section, error.option, error.source, error.lineno, error.args)
relaxed = configparser.ConfigParser(strict=False)
relaxed.read_string("[web]\nport = 80\nport = 443\n[web]\nhost = a\n")
print(dict(relaxed["web"]))
