# behaviour: xml.etree.ElementTree.fromstring.locates-errors
# known-failure: malformed XML raises a ValueError without a position; there is no ParseError
# known-signature: stdout line 1: expected "ParseError ('junk after document element: line 1, column 4',)", got "ValueError ('junk after document element',)"
# known-about: xml.etree.ElementTree.fromstring, xml.etree.ElementTree.ParseError
import xml.etree.ElementTree as ET

for text in ("<a/>junk", "<a></b>", "<a><b></a>", '<a x="1" x="2"/>', "<a x=1/>", "<a>&nope;</a>", "<a>", "", "<a/><b/>", "x"):
    try:
        print(ET.fromstring(text).tag)
    except Exception as error:
        print(type(error).__name__, error.args)
