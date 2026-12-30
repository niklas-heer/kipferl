# behaviour: re.compile.match-positions-in-characters
import re

texts = ['aüb"c"', "ä€b€", "x😀y😀", "ae\u0301b e\u0301", "plain text", ""]
for text in texts:
    for pattern in ["b", '"', "€", "😀", ".", "[^a]", "\u0301", r"\w+", r"(?P<last>.)b", "c|$"]:
        compiled = re.compile(pattern)
        print(repr(text), repr(pattern), [(m.start(), m.end(), m.span(), text[m.start() : m.end()] == m.group()) for m in compiled.finditer(text)])
        found = [compiled.search(text, 2), compiled.search(text, 1, 3), compiled.match(text, 1), compiled.fullmatch(text)]
        print([m and (m.span(), m.pos, m.endpos) for m in found])
        print(compiled.sub(lambda m: str(m.start()), text), compiled.split(text))
