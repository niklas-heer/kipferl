# behaviour: configparser.ConfigParser.default-section-fills-the-others
# known-failure: DEFAULT is an ordinary section and does not fill the others
# known-signature: KeyError: 'host'
import configparser

parser = configparser.ConfigParser()
parser.read_string("[DEFAULT]\nport = 80\nhost = local\n[web]\nport = 443\n")
print(parser.sections())
print(parser.get("web", "port"), parser.get("web", "host"))
