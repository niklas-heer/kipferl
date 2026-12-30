# behaviour: xml.etree.ElementTree.fromstring.joins-text-around-comments-and-sections
# behaviour: xml.etree.ElementTree.tostring.escapes-text
import xml.etree.ElementTree as ElementTree

root = ElementTree.fromstring(
    "<a x='&lt;&amp;&#65;&#x42;'>one &amp; <!-- no --> two<![CDATA[ <three> & ]]>&gt;<b/>tail<!-- no --> more<c><![CDATA[]]></c><d> </d>\n</a>")
print(root.attrib, repr(root.text), [(child.tag, child.text, child.tail) for child in root])
print(ElementTree.tostring(root))
many = ElementTree.fromstring("<a b='" + "&quot;" * 20000 + "'>" + "&amp;" * 20000 + "</a>")
print(len(many.text), len(many.attrib["b"]), len(ElementTree.tostring(many)))
