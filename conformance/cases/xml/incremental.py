# behaviour: xml.etree.ElementTree.iterparse.gives-events-while-it-reads
# behaviour: xml.etree.ElementTree.XMLPullParser.takes-data-in-parts
import io
import os
import tempfile
import xml.etree.ElementTree as ET

DOCUMENT = b"<a xmlns='urn:a' xmlns:p='urn:p'><b>1</b>\n<p:c k='v'><!-- note --><?do it?>2</p:c></a>"


def show(node):
    if not ET.iselement(node):
        return node
    return node.tag if isinstance(node.tag, str) else node.text


print([(event, show(node)) for event, node in ET.iterparse(io.BytesIO(DOCUMENT))])
names = ("start", "end", "start-ns", "end-ns", "comment", "pi")
found = ET.iterparse(io.BytesIO(DOCUMENT), events=names)
print(found.root, iter(found) is found, type(next(found)).__name__)
print([(event, show(node)) for event, node in found], found.root.tag, next(found, "end"))
with tempfile.TemporaryDirectory() as folder:
    path = os.path.join(folder, "a.xml")
    with open(path, "wb") as file:
        file.write(b"<list>" + b"".join(b"<item><n>%d</n></item>" % i for i in range(3000)) + b"</list>")
    total = 0
    for event, element in ET.iterparse(path):
        if element.tag == "item":
            total += int(element.findtext("n"))
            element.clear()
    print(total)
try:
    for event, element in ET.iterparse(io.BytesIO(b"<a><b/><c></a>")):
        print(event, element.tag)
except ET.ParseError as error:
    print(error, error.code, error.position)
parser = ET.XMLPullParser(["start", "end"])
for part in ("<a><b k='", "1'>te", "xt</b", "><c/>", "</a>"):
    parser.feed(part)
    print(part, [(event, node.tag, node.attrib) for event, node in parser.read_events()])
print(parser.close(), list(parser.read_events()))
for call in (lambda: parser.feed("x"), lambda: ET.XMLPullParser(["begin"]), lambda: ET.iterparse(io.BytesIO(b"<a/>"), ["finish"])):
    try:
        print(call())
    except ValueError as error:
        print(error)
print(ET.fromstringlist(["<a><b", "/>", "</a>"])[0].tag, [e.tag for e in ET.XMLID("<a id='1'><b id='2'/></a>")[1].values()])
