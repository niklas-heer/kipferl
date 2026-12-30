# behaviour: xml.etree.ElementTree.fromstring.uses-the-document-type
import xml.etree.ElementTree as ET

root = ET.fromstring(
    """<?xml version="1.0" standalone="yes"?>
<!DOCTYPE a [
  <!-- the parts of a -->
  <!ELEMENT a (b | c)*> <!ELEMENT b (#PCDATA)> <!ELEMENT c EMPTY>
  <!ATTLIST b kind (big|small) "small" id ID #IMPLIED
              words NMTOKENS "  one   two " lang CDATA #FIXED " en ">
  <!ENTITY name "Kipf&#101;rl"> <!ENTITY both "&name; &amp; <c/>&name;">
  <!NOTATION gif SYSTEM "gif">
]>
<a><b>&both;</b><b kind="big" words=" three  four "/><c title="&name;!"/></a>"""
)
for element in root.iter():
    print(element.tag, element.attrib, repr(element.text), repr(element.tail))
