# behaviour: configparser.ConfigParser.read_string.rejects-a-repeated-option
# volatile: traceback
# known-failure: a repeated option is accepted and the last value wins
# known-signature: exit:1 became exit:0
import configparser

parser = configparser.ConfigParser()
parser.read_string("[web]\nport = 80\nport = 443\n")
print(parser.get("web", "port"))
