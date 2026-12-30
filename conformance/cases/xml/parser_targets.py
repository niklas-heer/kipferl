# behaviour: xml.etree.ElementTree.XMLParser.calls-its-target
# behaviour: xml.etree.ElementTree.TreeBuilder.builds-elements-from-calls
import xml.etree.ElementTree as ET


class Target:
    def start(self, tag, attributes):
        print("start", tag, attributes)

    def end(self, tag):
        print("end", tag)

    def data(self, data):
        print("data", repr(data))

    def comment(self, text):
        print("comment", repr(text))

    def pi(self, target, text):
        print("pi", target, repr(text))

    def start_ns(self, prefix, uri):
        print("start_ns", repr(prefix), uri)

    def end_ns(self, prefix):
        print("end_ns", repr(prefix))

    def doctype(self, name, public, system):
        print("doctype", name, public, system)

    def close(self):
        return "closed"


parser = ET.XMLParser(target=Target())
parser.feed("<!DOCTYPE a PUBLIC '-//X' 'x.dtd' [<!ENTITY e 'text'>]>\n<a xmlns='urn:a' xmlns:p='urn:p' p:k='1'>")
parser.feed("one\ntwo &amp; &#65; &e;<![CDATA[<raw>]]><!-- c --><?do it now?><b/></a>")
print(parser.close())


class Depth:
    depth = deepest = 0

    def start(self, tag, attributes):
        self.depth += 1
        self.deepest = max(self.deepest, self.depth)

    def end(self, tag):
        self.depth -= 1

    def close(self):
        return self.deepest


print(ET.fromstring("<a><b><c/></b><b/></a>", ET.XMLParser(target=Depth())))
builder = ET.TreeBuilder(insert_comments=True, insert_pis=True)
builder.start("a", {"k": "v"})
builder.data("one ")
builder.data("two")
builder.comment("note")
builder.data("tail")
builder.pi("do", "it")
builder.start("b", {})
builder.end("b")
builder.end("a")
print(ET.tostring(builder.close()))
parser = ET.XMLParser(target=ET.TreeBuilder(insert_comments=True))
print(ET.tostring(ET.fromstring("<a>1<!-- kept -->2<?gone?>3</a>", parser)), ET.tostring(ET.fromstring("<a>1<!-- gone -->2</a>")))
parser = ET.XMLParser()
parser.entity["company"] = "ACME"
print(ET.fromstring("<!DOCTYPE a SYSTEM 'a.dtd'><a>&company;</a>", parser).text)
for call in (lambda: ET.TreeBuilder().end("a"), lambda: ET.TreeBuilder().start("a", 3), lambda: ET.XMLParser(encoding=3)):
    try:
        call()
    except Exception as error:
        print(type(error).__name__, error)
