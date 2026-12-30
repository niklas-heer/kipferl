# behaviour: re.findall.counts-lone-surrogates-as-one-character
# behaviour: re.finditer.counts-lone-surrogates-as-one-character
# behaviour: re.search.counts-lone-surrogates-as-one-character
# behaviour: re.sub.keeps-lone-surrogates
# behaviour: re.split.keeps-lone-surrogates
import json
import re

text = json.loads('"\\ud800 x=1 \\u00e9 y=2 \\udc80\\ud83d\\ude00z"')
print(re.findall(r"\w=\d", text))
print([(match.span(), ascii(match.group()), match.span(1)) for match in re.finditer(r"(\w)=\d", text)])
match = re.search(r"(?P<sign>[^\x00-\x7f]) (y)", text)
print(match.span(), match.span("sign"), ascii(match.groups()), match.start(2), match.end(), match.string == text)
print(ascii(re.sub(r"\d", "<\ud800>", text)), ascii(re.sub(r"(\S)=", r"\1\\\1", text)))
print(ascii(re.sub("[xy]", lambda found: found.group() * 2 + "\udfff", text)), ascii(re.subn(" ", "", text)))
print(ascii(re.split(r"[xy]=", text)), ascii(re.split("(\ud800| \udc80)", text)))
for pattern in ["\ud800", "[\ud7ff-\udfff]", "[^\ud800]", r"\ud800", "\\\udc80", r"[\udc80a]", "\ud800|z", "\ud800+", r"\W+", "(?i)\ud800 X"]:
    print(ascii(pattern), [found.span() for found in re.compile(pattern).finditer(text)])
print(re.match("\ud800", text).end(), re.fullmatch(".*", text).end(), re.compile("y").search(text, 6, 9).span())
try:
    re.compile("\ud800\n(*")
except re.error as error:
    print(error, error.pos, error.lineno, error.colno)
