# behaviour: xml.etree.ElementTree.indent.adds-line-breaks-and-spaces
# behaviour: xml.etree.ElementTree.dump.prints-an-element
import xml.etree.ElementTree as ET

TEXT = "<a><b>text</b><c><d/><e>x<f/></e></c><g>  </g>kept</a>"
for options in ({}, {"space": "\t"}, {"space": "-", "level": 2}, {"space": ""}):
    root = ET.fromstring(TEXT)
    ET.indent(root, **options)
    print(repr(ET.tostring(root, "unicode")))
    ET.indent(root, **options)
    print(len(ET.tostring(root)))
tree = ET.ElementTree(ET.fromstring(TEXT))
ET.indent(tree)
ET.dump(tree)
ET.dump(ET.fromstring("<a b='&#252;'>\u00fc</a>"))
empty = ET.Element("empty")
ET.indent(empty)
ET.dump(empty)
try:
    ET.indent(root, level=-1)
except ValueError as error:
    print(error)
root = ET.Element("a")
root.append(ET.Comment(" note <&> "))
root.append(ET.ProcessingInstruction("do", "it <&>"))
root.append(ET.PI("alone"))
print(ET.tostring(root), root[0].tag is ET.Comment, root[1].tag is ET.PI, root[1].text)
print(ET.tostring(root, method="html"), ET.tostringlist(root, "unicode"), ET.tostring(ET.fromstring("<p>a<br/>b<i/></p>"), method="html"))
print(ET.canonicalize("<a  b='2' a='1'><c/><!-- gone --> x </a>"), ET.canonicalize("<a> x </a>", strip_text=True))
