# behaviour: configparser.ConfigParser.get.rejects-a-lone-percent-sign
# known-failure: % has no meaning, so a lone one is accepted
# known-signature: stdout line 1: expected 'InterpolationSyntaxError (\'limit\', \'disk\', "\'%\' must be followed by \'%\' or \'(\', found: \'%\'")', got '50%'
import configparser

parser = configparser.ConfigParser()
parser.read_string("[disk]\nlimit = 50%\n")
try:
    print(parser.get("disk", "limit"))
except configparser.Error as error:
    print(type(error).__name__, error.args)
