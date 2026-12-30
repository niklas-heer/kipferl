# behaviour: configparser.ConfigParser.read_string.rejects-a-repeated-section
# volatile: traceback
# known-failure: a repeated section is accepted and the parts are joined
# known-signature: exit:1 became exit:0
import configparser

parser = configparser.ConfigParser()
parser.read_string("[web]\nport = 80\n[web]\nhost = local\n")
print(parser.get("web", "port"))
