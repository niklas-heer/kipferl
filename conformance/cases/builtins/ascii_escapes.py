# behaviour: builtins.ascii.escapes-every-character-beyond-ascii
class Named:
    def __repr__(self):
        return "<Größe 🎉>"


for value in ("plain", "é ü", "日本", "🎉", "it's", "\n\x7f\x80\xa0", ["é", ("ü",)], {"ß": 1}, Named(), 3, None):
    print(ascii(value), "%a" % (value,), "{!a}".format(value), f"{value!a}")
print("%12a|%-12a|%.4a" % ("é", "é", "é日"), "{0!a:>12}|{0!a:<8}|".format("é"))
print("%r %s" % ("é", "é"), "{0!r} {0!s}".format("é"))
