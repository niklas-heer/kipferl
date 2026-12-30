# behaviour: xml.etree.ElementTree.fromstring.reads-attributes-tails-and-entities
# behaviour: xml.etree.ElementTree.tostring.escapes-attributes
import xml.etree.ElementTree as ET

for text in (
    "<a x=\"1 2\" y='q'>t<b/>tail</a>", '<a  k = "&amp;lt; > \u00fc"\n/>', "<a>t<b>u</b>v<c>w</c>x</a>",
    '<?xml version="1.0"?>\n<!-- c --><!DOCTYPE a>\n<a>1<!-- <x> -->2</a>\n', "<a><![CDATA[<x>&]]>y</a>",
    "<a>&#65;&#x42;&lt;&quot;&apos;</a>", "<ab><a></a></ab>",
):
    root = ET.fromstring(text)
    print(root.tag, root.attrib, repr(root.text), [(child.tag, child.text, child.tail) for child in root])
    print(ET.tostring(root), ET.tostring(root, encoding="unicode"))
root = ET.Element("a", {"k": 'a "q" <&>\n\t\u00fc'})
root.text = 'a "q" <&>\n'
ET.SubElement(root, "b", n="1").tail = "end\u00fc"
print(ET.tostring(root), ET.tostring(root, encoding="unicode"), ET.tostring(root, encoding="utf-8").decode() == ET.tostring(root, encoding="unicode"))
shared = {"k": "1"}
ET.Element("a", shared, extra="2")
print(shared)
