# behaviour: xml.etree.ElementTree.parse.reads-and-changes-a-pom
import os
import tempfile
import xml.etree.ElementTree as ET

POM = """<?xml version="1.0" encoding="UTF-8"?>
<!-- built by hand -->
<project xmlns="http://maven.apache.org/POM/4.0.0" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"
         xsi:schemaLocation="http://maven.apache.org/POM/4.0.0 http://maven.apache.org/xsd/maven-4.0.0.xsd">
  <modelVersion>4.0.0</modelVersion>
  <groupId>org.example</groupId>
  <artifactId>shop</artifactId>
  <version>1.2.3-SNAPSHOT</version>
  <properties>
    <java.version>21</java.version>
    <project.build.sourceEncoding>UTF-8</project.build.sourceEncoding>
  </properties>
  <dependencies>
    <dependency>
      <groupId>org.junit.jupiter</groupId>
      <artifactId>junit-jupiter</artifactId>
      <version>5.10.0</version>
      <scope>test</scope>
    </dependency>
    <dependency>
      <groupId>com.google.guava</groupId>
      <artifactId>guava</artifactId>
      <version>33.0.0-jre</version>
    </dependency>
  </dependencies>
</project>
"""
MAVEN = "http://maven.apache.org/POM/4.0.0"
names = {"m": MAVEN}
with tempfile.TemporaryDirectory() as folder:
    path = os.path.join(folder, "pom.xml")
    with open(path, "w", encoding="utf-8") as file:
        file.write(POM)
    tree = ET.parse(path)
    root = tree.getroot()
    print(root.tag, root.attrib)
    print(root.find("version"), root.find("m:version", names).text, root.findtext(f"{{{MAVEN}}}artifactId"))
    print({e.tag.split("}")[1]: e.text for e in root.find("m:properties", names)})
    for dependency in root.findall(".//m:dependency", names):
        print(":".join(dependency.findtext(f"m:{part}", "compile", names) for part in ("groupId", "artifactId", "version", "scope")))
    print([d.findtext("m:artifactId", namespaces=names) for d in root.findall(".//m:dependency[m:scope='test']", names)])
    root.find("m:version", names).text = "1.2.3"
    ET.register_namespace("", MAVEN)
    ET.indent(tree, "    ")
    tree.write(path, encoding="UTF-8", xml_declaration=True)
    with open(path, encoding="utf-8") as file:
        print(file.read())
