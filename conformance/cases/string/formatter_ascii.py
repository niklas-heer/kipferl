# behaviour: string.Formatter.converts-with-ascii
from string import Formatter

print(Formatter().format("{0!a} {0!a:>8}", "é"), Formatter().vformat("{x!a}", (), {"x": ["ü"]}))
