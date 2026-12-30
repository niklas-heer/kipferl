# behaviour: xml.etree.ElementTree.Element.find.understands-paths
# behaviour: xml.etree.ElementTree.Element.findtext.gives-text-or-the-default
# behaviour: xml.etree.ElementTree.Element.iterfind.gives-the-elements-one-by-one
import xml.etree.ElementTree as ET

root = ET.fromstring(
    "<shop><shelf n='1'><book id='a'><title>One</title><price>5</price></book>"
    "<book id='b' lang='de'><title>Two <i>and</i> half</title></book><cd id='c'/></shelf>"
    "<shelf n='2'><book id='d' lang='en'><title/></book></shelf><!-- note --></shop>"
)
for path in (
    "shelf", "shelf/book", ".//book", "./shelf//title", "*", "*/*", ".", "..", "shelf/..", ".//title/..", ".//book/../cd",
    ".//book[@lang]", ".//book[@lang='de']", ".//book[@lang!='de']", ".//*[@id]", ".//book[title]", ".//book[title='One']",
    ".//book[title!='One']", ".//title[.='Two and half']", ".//book[1]", ".//book[2]", ".//book[last()]", "shelf/book[last()-1]",
    ".//book[@lang][title]", "shelf/", ".//i", "nothing", "shelf/nothing", " shelf ",
):
    print(path, [e.get("id") or e.get("n") or e.tag for e in root.findall(path)], root.find(path) is None)
print(root.findtext("shelf/book/title"), root.findtext("shelf[2]/book/title"), root.findtext("no"), root.findtext("no", "-"), root.findtext("no", default=3))
found = root.iterfind(".//book")
print(next(found).attrib, [e.attrib for e in found], next(found, None))
for path in ("/shelf", "shelf[", "shelf[0]", "shelf[last()+1]", "shelf[first()]", "shelf[@n", "shelf//", "shelf[]", ".//[1]", "shelf[@n=1]", 3, None):
    try:
        print(path, len(root.findall(path)))
    except Exception as error:
        print(path, type(error).__name__, error)
tree = ET.ElementTree(root)
print(tree.find("shelf").attrib, tree.findtext(".//price"), len(tree.findall(".//book")), sum(1 for _ in tree.iterfind("*")), sum(1 for _ in tree.iter("book")))
