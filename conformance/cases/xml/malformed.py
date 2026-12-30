# behaviour: xml.etree.ElementTree.fromstring.locates-errors
import xml.etree.ElementTree as ET

for text in ("<a/>junk", "<a></b>", "<a><b></a>", '<a x="1" x="2"/>', "<a x=1/>", "<a>&nope;</a>", "<a>", "", "<a/><b/>", "x"):
    try:
        print(ET.fromstring(text).tag)
    except Exception as error:
        print(type(error).__name__, error.args)
