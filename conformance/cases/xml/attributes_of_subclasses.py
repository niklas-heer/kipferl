# behaviour: xml.etree.ElementTree.Element.keeps-attributes-of-a-subclass-apart
# behaviour: xml.etree.ElementTree.TreeBuilder.keeps-attributes-of-a-subclass-apart
# behaviour: xml.etree.ElementTree.XMLParser.keeps-attributes-of-a-subclass-apart
import copy
import pickle
import xml.etree.ElementTree as ET


class Node(ET.Element):
    def __init__(self, tag):
        super().__init__(tag)
        self._children = "mine"

    def _check_index(self, index):
        return "my own", index


class Builder(ET.TreeBuilder):
    def __init__(self):
        super().__init__()
        self._data = self._root = self._last = self._stack = self._this = "mine"


class Parser(ET.XMLParser):
    def __init__(self):
        super().__init__()
        self._target = self._handlers = self._encoding = self._expat = "mine"


node = Node("a")
node.append(ET.Element("b"))
ET.SubElement(node, "c").text = "text"
node[0] = ET.Element("d")
print(node._children, node._check_index(1), len(node), ET.tostring(node), [child.tag for child in node.iter()])
builder = Builder()
builder.start("a", {})
builder.data("x")
builder.end("a")
print(ET.tostring(builder.close()), builder._data)
parser = Parser()
parser.feed("<a>1</a>")
print(ET.tostring(parser.close()), parser._target)

for original in [node, ET.fromstring("<a x='1'>t<b/>u<c>v</c></a>")]:
    print(type(copy.copy(original)).__name__, ET.tostring(copy.copy(original)))
    print(type(copy.deepcopy(original)).__name__, ET.tostring(copy.deepcopy(original)))
    print(sorted(original.__getstate__()), len(original.__getstate__()["_children"]))
    for protocol in range(6):
        try:
            loaded = pickle.loads(pickle.dumps(original, protocol))
        except TypeError as error:
            print(protocol, error)
        else:
            print(protocol, type(loaded).__name__, ET.tostring(loaded), loaded.tail)
try:
    node.__setstate__(3)
except TypeError as error:
    print(error)
