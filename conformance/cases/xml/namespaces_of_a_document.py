# behaviour: xml.etree.ElementTree.fromstring.puts-the-namespace-into-the-names
# known-failure: the names keep the prefix of the document, CPython puts the address of the namespace into them
# known-signature: ValueError: cannot use non-qualified names with default_namespace option
import xml.etree.ElementTree as ET

root = ET.fromstring('<a xmlns="urn:one" xmlns:t="urn:two" t:key="1"><t:b/></a>')
print(root.tag, root.attrib, [child.tag for child in root])
print(ET.tostring(root, "unicode", default_namespace="urn:one"))
