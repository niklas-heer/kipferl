# behaviour: xml.etree.ElementTree.tostring.has-the-options-of-write
# behaviour: xml.etree.ElementTree.ElementTree.write.writes-files-and-streams
import io
import xml.etree.ElementTree as ET

root = ET.Element("{urn:a}root", {"{urn:b}key": "1 < \"2\"\n", "{urn:a}id": "x"})
child = ET.SubElement(root, "{urn:a}empty")
child.tail = "\u00e9 & \u20ac"
ET.SubElement(root, "{http://www.w3.org/1999/xhtml}br")
page = ET.Element("p", {"title": "a<b"})
ET.SubElement(page, "br")
ET.SubElement(page, "script").text = "1 < 2"
ET.SubElement(page, "b")
for element in (root, page):
    print(ET.tostring(element), ET.tostring(element, short_empty_elements=False))
    print(ET.tostring(element, xml_declaration=True), ET.tostring(element, "unicode", xml_declaration=True))
    print(ET.tostring(element, "latin-1"), ET.tostring(element, "latin-1", xml_declaration=False))
    print(ET.tostring(element, "unicode", "html"), ET.tostring(element, encoding="unicode", method="text"))
    for name in ("urn:a", "urn:other"):
        try:
            print(ET.tostring(element, "unicode", default_namespace=name))
        except ValueError as error:
            print(error)
    tree = ET.ElementTree(element)
    text, data = io.StringIO(), io.BytesIO()
    tree.write(text, "unicode", short_empty_elements=False)
    tree.write(file_or_filename=data, encoding="utf-8", xml_declaration=True)
    print(text.getvalue(), data.getvalue())
    tree.write(file_or_filename="page.xml", encoding="unicode", short_empty_elements=False)
    with open("page.xml", "rb") as file:
        print(file.read())
try:
    ET.tostring(page, method="other")
except ValueError as error:
    print(error)
try:
    ET.ElementTree(page).write(io.StringIO())
except TypeError as error:
    print(type(error).__name__)
