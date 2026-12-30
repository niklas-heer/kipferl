# behaviour: configparser.ConfigParser.works-like-a-mapping
# behaviour: configparser.SectionProxy.converts-with-a-fallback
# behaviour: configparser.ConfigParser.getboolean.knows-the-usual-words
import configparser

parser = configparser.ConfigParser({"timeout": "30"}, converters={"list": lambda text: text.split(",")})
parser["web"] = {"port": "8080", "ratio": "0.5", "debug": "On", "hosts": "a,b"}
web = parser["web"]
print(isinstance(web, configparser.SectionProxy), web, web.name, len(web), "PORT" in web, "db" in parser, list(web), list(parser), len(parser))
print(web.getint("port"), web.getfloat("ratio"), web.getboolean("debug"), web.getlist("hosts"), parser.getlist("web", "hosts"))
print(web.get("none"), web.get("none", "x"), web.getint("none", 5), web.getint("none"), parser.get("web", "none", fallback=None), parser.getboolean("db", "x", fallback=True))
print(web["timeout"], parser.has_option("web", "timeout"), parser.defaults(), parser.items("web", vars={"port": "1"}))
web["name"] = "main"
del web["ratio"]
print(dict(web), parser.remove_option("web", "debug"), parser.remove_option("web", "debug"), parser.remove_section("db"))
for word in ("1", "yes", "TRUE", "on", "0", "no", "False", "off", "maybe"):
    web["flag"] = word
    try:
        print(word, web.getboolean("flag"))
    except ValueError as error:
        print(type(error).__name__, error.args)
print(parser.pop("web").name, parser.sections())
try:
    del parser["DEFAULT"]
except ValueError as error:
    print(type(error).__name__, error.args)
