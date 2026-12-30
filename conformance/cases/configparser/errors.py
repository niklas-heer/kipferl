# behaviour: configparser.Error.is-the-base-of-all-errors
# behaviour: configparser.ConfigParser.get.reports-missing-names
# behaviour: configparser.ConfigParser.read_string.reports-lines-it-cannot-read
import configparser

parser = configparser.ConfigParser()
parser.read_string("[web]\nport = many\n")
calls = (
    lambda: parser.get("db", "port"),
    lambda: parser.get("web", "host"),
    lambda: parser.items("db"),
    lambda: parser.options("db"),
    lambda: parser.set("db", "port", "1"),
    lambda: parser.remove_option("db", "port"),
    lambda: parser.read_string("port = 1\n"),
    lambda: parser.read_string("[a]\njunk\nk = v\nmore junk\n", source="a.ini"),
)
for call in calls:
    try:
        call()
    except configparser.Error as error:
        print(type(error).__name__, error.args)
        print(str(error), "|", error.message)
for call in (lambda: parser.getint("web", "port"), lambda: parser.getboolean("web", "port"), lambda: parser["db"], lambda: parser["web"]["host"], lambda: parser.set("web", "port", 1)):
    try:
        print(call())
    except Exception as error:
        print(type(error).__name__, error.args)
print(sorted(name for name in configparser.__all__ if name.endswith("Error")))
print(issubclass(configparser.MissingSectionHeaderError, configparser.ParsingError), issubclass(configparser.NoOptionError, configparser.Error))
