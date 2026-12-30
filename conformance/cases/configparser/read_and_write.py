# behaviour: configparser.ConfigParser.write.keeps-sections-and-long-values
# behaviour: configparser.ConfigParser.read.skips-files-that-do-not-exist
# behaviour: configparser.ConfigParser.read_dict.turns-values-into-text
# behaviour: configparser.ConfigParser.read_file.takes-lines
import configparser
import io
import pathlib

parser = configparser.ConfigParser(allow_no_value=True)
parser.read_dict({"DEFAULT": {"level": 2.5}, "web": {"Port": 80, "hosts": "a\nb\nc", "debug": None}, "empty": {}})
for spaces in (True, False):
    stream = io.StringIO()
    parser.write(stream, space_around_delimiters=spaces)
    print(stream.getvalue())
with open("site.ini", "w") as stream:
    parser.write(stream)
again = configparser.ConfigParser(allow_no_value=True)
print(again.read(["missing.ini", pathlib.Path("site.ini")]), again.read("missing.ini"))
print(again == parser, {name: dict(again[name]) for name in again})
again.read_file(["[extra]\n", "key: value\n", "  more\n"])
print(again["extra"]["key"].split("\n"))
