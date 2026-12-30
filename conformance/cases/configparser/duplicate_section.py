# behaviour: configparser.ConfigParser.read_string.rejects-a-repeated-section
# behaviour: configparser.ConfigParser.add_section.rejects-a-repeated-section
import configparser

parser = configparser.ConfigParser()
try:
    parser.read_string("[web]\nport = 80\n[web]\nhost = a\n", source="site.ini")
except configparser.DuplicateSectionError as error:
    print(type(error).__name__, error, error.section, error.source, error.lineno)
for name in ("web", "DEFAULT", 3, "db"):
    try:
        parser.add_section(name)
        print("added", parser.sections())
    except Exception as error:
        print(type(error).__name__, error.args)
