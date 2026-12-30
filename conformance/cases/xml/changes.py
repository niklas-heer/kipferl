# behaviour: xml.etree.ElementTree.Element.is-a-sequence-of-its-children
# behaviour: xml.etree.ElementTree.Element.remove.takes-out-one-child
# behaviour: xml.etree.ElementTree.Element.iter.sees-changes-of-the-tree
import copy
import xml.etree.ElementTree as ET

root = ET.fromstring("<a k='1'><b/>x<c><d/>y</c><b n='2'/></a>")
tags = lambda: [child.tag for child in root]
print(len(root), root[0].tag, root[-1].attrib, [e.tag for e in root[1:]], [e.tag for e in root[::-1]], root[1] in root, list(root) == root[:])
print([e.tag for e in root.iter()], [e.attrib for e in root.iter("b")], [e.tag for e in root.iter("*")], list(root.itertext()))
print(root.get("k"), root.get("z"), root.get("z", 7), root.set("m", "2"), root.keys(), root.items())
root.append(ET.Element("e"))
root.insert(0, ET.Element("first"))
root.insert(-1, ET.Element("nearly"))
root.extend([ET.Element("x"), ET.Element("y")])
print(tags())
root[0] = ET.Element("start")
root[1:3] = [ET.Element("one"), ET.Element("two"), ET.Element("three")]
del root[-1]
del root[:1]
print(tags())
root.remove(root[1])
print(tags(), ET.tostring(root))
for child in list(root):
    if len(child.tag) < 4:
        root.remove(child)
print(tags())


def attempt(function):
    try:
        print(function())
    except Exception as error:
        print(type(error).__name__, error)


other = ET.Element("b")
attempt(lambda: root[99])
attempt(lambda: root["k"])
attempt(lambda: root.__setitem__(99, other))
attempt(lambda: root.__setitem__(0, 3))
attempt(lambda: root.__setitem__(slice(0, 1), [3]))
attempt(lambda: root.__delitem__(99))
attempt(lambda: root.append("b"))
attempt(lambda: root.append(None))
attempt(lambda: root.insert(0, "b"))
attempt(lambda: root.extend([other, "b"]))
attempt(lambda: root.extend(3))
attempt(lambda: root.remove(ET.Element("b")))
attempt(lambda: root.remove("b"))
attempt(lambda: ET.Element("a", 3))
attempt(lambda: ET.SubElement("a", "b"))
print(tags())
seen = []
for element in root.iter():
    seen.append(element.tag)
    if element.tag == "three":
        ET.SubElement(element, "new").append(ET.Element("inner"))
print(seen)
shallow, deep = copy.copy(root), copy.deepcopy(root)
root[0].set("changed", "yes")
print(shallow[0].attrib, deep[0].attrib, shallow is root, len(shallow) == len(deep))
made = root.makeelement("made", {"q": "1"})
print(type(made).__name__, made.tag, made.attrib, made.text, made.tail, len(made))
root.clear()
print(root.tag, root.attrib, root.text, root.tail, len(root), ET.iselement(root), ET.iselement("a"))
