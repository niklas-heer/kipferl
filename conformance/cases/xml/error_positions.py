# behaviour: xml.etree.ElementTree.ParseError.has-the-code-and-the-position
# behaviour: xml.etree.ElementTree.fromstring.reads-other-encodings
import xml.etree.ElementTree as ET

for text in (
    "<a>\n  <b></c>\n</a>", "<a>\n  text & more</a>", "<a", "<a b='1", "<a><!-- x -- y --></a>", "<a><![CDATA[x</a>", "<p:a/>",
    "<a xmlns:p=''/>", "<a xmlns:xml='x'/>", "<a x:k='1' y:k='2' xmlns:x='u' xmlns:y='u'/>", " <?xml version='1.0'?><a/>",
    "<?xml version='1.0' encodin='utf-8'?><a/>", "<a>&#0;</a>", "<a>]]></a>", "<a b='<'/>", "<!DOCTYPE a [<!ENTITY e '&e;'>]><a>&e;</a>",
    "<!DOCTYPE a [<!ENTITY e SYSTEM 'file:///etc/hostname'>]><a>&e;</a>", "<!DOCTYPE a [<!ENTITY e '<b>'>]><a>&e;</a>",
    "<!DOCTYPE a [<!ELEMENT a>]><a/>", "\u00fc", "<\u00fc>\u00e4\u00f6<</\u00fc>", "<a/>\n\ntext", "\n\n",
    b"<a>\xff</a>", b"<?xml version='1.0' encoding='utf-16'?><a/>", b"\xef\xbb\xbf<a>&</a>",
):
    try:
        print(ET.fromstring(text))
    except ET.ParseError as error:
        print(error, error.code, error.position, isinstance(error, SyntaxError))
grown = "<!DOCTYPE a [<!ENTITY a0 'aaaaaaaaaaaaaaaaaaaa'>"
for number in range(1, 10):
    grown += f"<!ENTITY a{number} '{f'&a{number - 1};' * 10}'>"
try:
    ET.fromstring(grown + "]><a>&a9;</a>")
except ET.ParseError as error:
    print(error, error.code)
text = "<?xml version='1.0' encoding='%s'?><a k='\u00e4'>\u00fc\u20ac</a>"
for name in ("utf-8", "UTF-16", "cp1252"):
    root = ET.fromstring((text % name).encode(name))
    print(name, root.text == "\u00fc\u20ac", root.get("k") == "\u00e4")
print(ET.fromstring(text % "latin-1").text == "\u00fc\u20ac", ET.fromstring(b"<a>\xfc</a>", ET.XMLParser(encoding="latin-1")).text == "\u00fc")
for value in (b"<?xml version='1.0' encoding='nope'?><a/>", 3, None):
    try:
        ET.fromstring(value)
    except (LookupError, TypeError) as error:
        print(type(error).__name__, error)
