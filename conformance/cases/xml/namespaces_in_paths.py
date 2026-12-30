# behaviour: xml.etree.ElementTree.Element.findall.takes-prefixes-for-namespaces
# behaviour: xml.etree.ElementTree.register_namespace.chooses-the-prefix-of-the-output
import xml.etree.ElementTree as ET

root = ET.fromstring(
    '<a xmlns="urn:one" xmlns:t="urn:two" t:key="1" key="2"><t:b xmlns:t="urn:three" t:k="3"/>'
    '<t:b/><c xmlns=""><d/></c><b xml:lang="de"/></a>'
)
for element in root.iter():
    print(element.tag, element.attrib)
names = {"o": "urn:one", "t": "urn:two", "": "urn:one"}
for path in ("o:b", "t:b", "b", "{urn:three}b", "{*}b", "{urn:two}*", "{}*", "c/d", "{}c/{}d", ".//{*}d", "*"):
    print(path, [e.tag for e in root.findall(path, names)], [e.tag for e in root.findall(path)] if ":" not in path[:2] else "")
for path in ("x:b", "o:b/x:c"):
    try:
        root.findall(path, names)
    except SyntaxError as error:
        print(type(error).__name__, error)
print(root.get("{urn:two}key"), root.get("key"), root[3].get("{http://www.w3.org/XML/1998/namespace}lang"))
print(ET.tostring(root, "unicode"))
ET.register_namespace("two", "urn:two")
ET.register_namespace("", "urn:one")
try:
    print(ET.tostring(root[1], "unicode"))
    print(ET.tostring(root[3], "unicode"))
    ET.register_namespace("ns7", "urn:seven")
except ValueError as error:
    print(error)
name = ET.QName("urn:two", "q")
element = ET.Element(name, {ET.QName("urn:six", "k"): name})
print(name, repr(name), name == "{urn:two}q", name < ET.QName("z"), hash(name) == hash("{urn:two}q"), ET.tostring(element))
