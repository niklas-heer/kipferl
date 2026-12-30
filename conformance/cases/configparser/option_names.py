# behaviour: configparser.ConfigParser.has_option.ignores-the-case-of-names
import configparser
import io

parser = configparser.ConfigParser()
parser.read_string("[web]\nPort = 80\n")
print(parser.has_option("web", "port"), parser.has_option("web", "PORT"))
stream = io.StringIO()
parser.write(stream)
print(repr(stream.getvalue()))
