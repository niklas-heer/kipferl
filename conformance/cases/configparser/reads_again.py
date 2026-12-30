# behaviour: configparser.ConfigParser.read_string.adds-to-earlier-values
import configparser

parser = configparser.ConfigParser()
parser.read_string("[web]\nport = 80\nhost = local\n")
parser.read_string("[web]\nport = 443\n[mail]\nport = 25\n")
print(parser.sections())
print(parser.get("web", "port"), parser.get("web", "host"), parser.get("mail", "port"))
