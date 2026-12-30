# behaviour: xml.etree.ElementTree.parse.reads-a-feed
import io
import xml.etree.ElementTree as ET

FEED = """<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0" xmlns:atom="http://www.w3.org/2005/Atom" xmlns:content="http://purl.org/rss/1.0/modules/content/"
     xmlns:dc="http://purl.org/dc/elements/1.1/">
  <channel>
    <title>Bakery News</title>
    <link>https://example.org/</link>
    <atom:link href="https://example.org/feed.xml" rel="self" type="application/rss+xml"/>
    <description>Fresh &amp; warm</description>
    <item>
      <title>Vanilla crescents &#8211; a guide</title>
      <link>https://example.org/crescents?a=1&amp;b=2</link>
      <guid isPermaLink="false">post-1</guid>
      <pubDate>Mon, 02 Dec 2024 08:00:00 +0000</pubDate>
      <dc:creator>Ada</dc:creator>
      <category>Baking</category><category>Winter</category>
      <content:encoded><![CDATA[<p>Mix <b>flour</b> & butter.</p>]]></content:encoded>
    </item>
    <item>
      <title>Opening hours</title>
      <link>https://example.org/hours</link>
      <guid>https://example.org/hours</guid>
      <enclosure url="https://example.org/hours.mp3" length="1234" type="audio/mpeg"/>
    </item>
  </channel>
</rss>
"""
names = {"atom": "http://www.w3.org/2005/Atom", "dc": "http://purl.org/dc/elements/1.1/",
         "content": "http://purl.org/rss/1.0/modules/content/"}
tree = ET.parse(io.BytesIO(FEED.encode()))
root = tree.getroot()
channel = root.find("channel")
print(root.tag, root.get("version"), channel.findtext("title"), channel.findtext("description"))
print(channel.find("atom:link", names).attrib)
for item in root.iter("item"):
    print(ascii(item.findtext("title")), item.findtext("link"), item.find("guid").get("isPermaLink", "true"))
    print(item.findtext("dc:creator", "unknown", names), [c.text for c in item.findall("category")], item.findtext("content:encoded", namespaces=names))
    enclosure = item.find("enclosure")
    if enclosure is not None:
        print(int(enclosure.get("length")), enclosure.get("url"))
channel.remove(channel.findall("item")[1])
ET.SubElement(channel, "generator").text = "generator <test>"
output = io.BytesIO()
tree.write(output, encoding="utf-8", xml_declaration=True)
print(output.getvalue().decode())
