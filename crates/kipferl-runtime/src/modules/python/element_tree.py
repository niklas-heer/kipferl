"""Read, change and write XML documents.

See https://docs.python.org/3.12/library/xml.etree.elementtree.html

This is Lib/xml/etree/ElementTree.py of CPython 3.12 without comments. The
classes Element, TreeBuilder and XMLParser follow Modules/_elementtree.c.
Copyright (c) 2001-2023 Python Software Foundation; All Rights Reserved. See
LICENSE-PSF.txt.
"""

# Copyright (c) 1999-2008 by Fredrik Lundh
#
# By obtaining, using, and/or copying this software and/or its associated
# documentation, you agree that you have read, understood, and will comply with
# the following terms and conditions:
#
# Permission to use, copy, modify, and distribute this software and its associated
# documentation for any purpose and without fee is hereby granted, provided that
# the above copyright notice appears in all copies, and that both that copyright
# notice and this permission notice appear in supporting documentation, and that
# the name of Secret Labs AB or the author not be used in advertising or publicity
# pertaining to distribution of the software without specific, written prior
# permission.
#
# SECRET LABS AB AND THE AUTHOR DISCLAIMS ALL WARRANTIES WITH REGARD TO THIS
# SOFTWARE, INCLUDING ALL IMPLIED WARRANTIES OF MERCHANT-ABILITY AND FITNESS. IN
# NO EVENT SHALL SECRET LABS AB OR THE AUTHOR BE LIABLE FOR ANY SPECIAL, INDIRECT
# OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES WHATSOEVER RESULTING FROM LOSS OF USE,
# DATA OR PROFITS, WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS
# ACTION, ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS
# SOFTWARE.

__all__ = [
    "Comment",
    "dump",
    "Element", "ElementTree",
    "fromstring", "fromstringlist",
    "indent", "iselement", "iterparse",
    "parse", "ParseError",
    "PI", "ProcessingInstruction",
    "QName",
    "SubElement",
    "tostring", "tostringlist",
    "TreeBuilder",
    "VERSION",
    "XML", "XMLID",
    "XMLParser", "XMLPullParser",
    "register_namespace",
    "canonicalize", "C14NWriterTarget",
    ]

VERSION = "1.3.0"

import sys
import re
import warnings
import io

from xml.etree import ElementPath

class ParseError(SyntaxError):
    pass

def iselement(element):
    return hasattr(element, 'tag')

def _name(value):
    return "None" if value is None else type(value).__name__

def _expect(value, argument):
    if not isinstance(value, Element):
        raise TypeError(f"{argument} must be xml.etree.ElementTree.Element, "
                        f"not {_name(value)}")

def _expect_child(value):
    if not isinstance(value, Element):
        raise TypeError(f'expected an Element, not "{type(value).__name__}"')

_paths = {}

def _is_path(path):
    try:
        return _paths[path]
    except (KeyError, TypeError):
        if not isinstance(path, str):
            return True
    result = (path[:3] == "{*}" or path[:2] == "{}" != path or
              re.search(r"[/*\[@.]", re.sub(r"\{[^}]*\}?", "", path)) is not None)
    if len(_paths) > 100:
        _paths.clear()
    _paths[path] = result
    return result

class Element:
    def __init__(self, tag, attrib={}, /, **extra):
        if not isinstance(attrib, dict):
            raise TypeError(f"Element() argument 2 must be dict, not {_name(attrib)}")
        self.tag = tag
        self._kipferl_children = []
        self.attrib = {**attrib, **extra}
        self.text = None
        self.tail = None

    def __repr__(self):
        return "<Element %r at %#x>" % (self.tag, id(self))

    def makeelement(self, tag, attrib, /):
        return Element(tag, attrib)

    def __copy__(self):
        elem = Element(self.tag)
        elem._kipferl_children = self._kipferl_children[:]
        if self.attrib:
            elem.attrib = self.attrib
        elem.text = self.text
        elem.tail = self.tail
        return elem

    def __deepcopy__(self, memo, /):
        from copy import deepcopy
        elem = Element(deepcopy(self.tag, memo), deepcopy(self.attrib, memo))
        elem.text = deepcopy(self.text, memo)
        elem.tail = deepcopy(self.tail, memo)
        elem._kipferl_children = [deepcopy(child, memo) for child in self._kipferl_children]
        memo[id(self)] = elem
        return elem

    def __reduce_ex__(self, protocol):
        if protocol < 2:
            raise TypeError("cannot pickle 'Element' object")
        return super().__reduce_ex__(protocol)

    def __getstate__(self):
        return {"tag": self.tag, "_children": self._kipferl_children, "attrib": self.attrib,
                "text": self.text, "tail": self.tail}

    def __setstate__(self, state):
        if not isinstance(state, dict):
            raise TypeError("Don't know how to unpickle \"%.200r\" as an Element" % (state,))
        self.tag = state["tag"]
        self._kipferl_children = list(state.get("_children") or ())
        self.attrib = state.get("attrib") or {}
        self.text = state.get("text")
        self.tail = state.get("tail")

    def __len__(self):
        return len(self._kipferl_children)

    def __bool__(self):
        warnings.warn(
            "Testing an element's truth value will always return True in "
            "future versions.  "
            "Use specific 'len(elem)' or 'elem is not None' test instead.",
            DeprecationWarning, stacklevel=2
            )
        return len(self._kipferl_children) != 0

    def __iter__(self):
        return iter(self._kipferl_children)

    def __reversed__(self):
        return reversed(self._kipferl_children)

    def __getitem__(self, index):
        try:
            return self._kipferl_children[index]
        except IndexError:
            raise IndexError("child index out of range") from None
        except TypeError:
            if isinstance(index, slice):
                raise
            raise TypeError("element indices must be integers") from None

    def __setitem__(self, index, element):
        if isinstance(index, slice):
            try:
                element = list(element)
            except TypeError:
                raise TypeError("assignment expects an iterable") from None
            for child in element:
                _expect_child(child)
            self._kipferl_children[index] = element
            return
        self._kipferl_check_index(index)
        _expect_child(element)
        self._kipferl_children[index] = element

    def __delitem__(self, index):
        if not isinstance(index, slice):
            self._kipferl_check_index(index)
        del self._kipferl_children[index]

    def _kipferl_check_index(self, index):
        try:
            self._kipferl_children[index]
        except IndexError:
            raise IndexError("child assignment index out of range") from None
        except TypeError:
            raise TypeError("element indices must be integers") from None

    def append(self, subelement, /):
        _expect(subelement, "append() argument 1")
        self._kipferl_children.append(subelement)

    def extend(self, elements, /):
        try:
            elements = list(elements)
        except TypeError:
            raise TypeError("'elements' must be an iterable") from None
        for element in elements:
            _expect_child(element)
            self._kipferl_children.append(element)

    def insert(self, index, subelement, /):
        _expect(subelement, "insert() argument 2")
        self._kipferl_children.insert(index, subelement)

    def remove(self, subelement, /):
        _expect(subelement, "remove() argument")
        self._kipferl_children.remove(subelement)

    def find(self, path, namespaces=None):
        if namespaces is not None or _is_path(path):
            return ElementPath.find(self, path, namespaces)
        for child in self._kipferl_children:
            if child.tag == path:
                return child

    def findtext(self, path, default=None, namespaces=None):
        if namespaces is not None or _is_path(path):
            return ElementPath.findtext(self, path, default, namespaces)
        for child in self._kipferl_children:
            if child.tag == path:
                return "" if child.text is None else child.text
        return default

    def findall(self, path, namespaces=None):
        if namespaces is not None or _is_path(path):
            return ElementPath.findall(self, path, namespaces)
        return [child for child in self._kipferl_children if child.tag == path]

    def iterfind(self, path, namespaces=None):
        return ElementPath.iterfind(self, path, namespaces)

    def clear(self):
        self.attrib = {}
        self._kipferl_children.clear()
        self.text = self.tail = None

    def get(self, key, default=None):
        return self.attrib.get(key, default)

    def set(self, key, value, /):
        self.attrib[key] = value

    def keys(self):
        return list(self.attrib)

    def items(self):
        return list(self.attrib.items())

    # Trees can be deep, so these two use no recursion. They look for the next
    # child as late as possible, because the program may change the tree.

    def iter(self, tag=None):
        if tag == "*":
            tag = None
        if tag is None or self.tag == tag:
            yield self
        node = self
        index = 0
        stack = []
        while True:
            children = node._kipferl_children
            if index < len(children):
                child = children[index]
                index += 1
                if tag is None or child.tag == tag:
                    yield child
                if child._kipferl_children:
                    stack.append((node, index))
                    node = child
                    index = 0
            elif stack:
                node, index = stack.pop()
            else:
                return

    def itertext(self):
        if self.text:
            yield self.text
        node = self
        index = 0
        stack = []
        while True:
            children = node._kipferl_children
            if index < len(children):
                child = children[index]
                index += 1
                if child.text:
                    yield child.text
                if child._kipferl_children:
                    stack.append((node, index))
                    node = child
                    index = 0
                elif child.tail:
                    yield child.tail
            elif stack:
                if node.tail:
                    yield node.tail
                node, index = stack.pop()
            else:
                return

def SubElement(parent, tag, attrib={}, /, **extra):
    _expect(parent, "SubElement() argument 1")
    if not isinstance(attrib, dict):
        raise TypeError(f"SubElement() argument 3 must be dict, not {_name(attrib)}")
    element = Element(tag, attrib, **extra)
    parent._kipferl_children.append(element)
    return element

def Comment(text=None):
    element = Element(Comment)
    element.text = text
    return element

def ProcessingInstruction(target, text=None):
    element = Element(ProcessingInstruction)
    element.text = target
    if text:
        element.text = element.text + " " + text
    return element

PI = ProcessingInstruction

class QName:
    def __init__(self, text_or_uri, tag=None):
        if tag:
            text_or_uri = "{%s}%s" % (text_or_uri, tag)
        self.text = text_or_uri
    def __str__(self):
        return self.text
    def __repr__(self):
        return '<%s %r>' % (self.__class__.__name__, self.text)
    def __hash__(self):
        return hash(self.text)
    def __le__(self, other):
        if isinstance(other, QName):
            return self.text <= other.text
        return self.text <= other
    def __lt__(self, other):
        if isinstance(other, QName):
            return self.text < other.text
        return self.text < other
    def __ge__(self, other):
        if isinstance(other, QName):
            return self.text >= other.text
        return self.text >= other
    def __gt__(self, other):
        if isinstance(other, QName):
            return self.text > other.text
        return self.text > other
    def __eq__(self, other):
        if isinstance(other, QName):
            return self.text == other.text
        return self.text == other

def _relative(path):
    if path[:1] == "/":
        path = "." + path
        warnings.warn(
            "This search is broken in 1.3 and earlier, and will be "
            "fixed in a future version.  If you rely on the current "
            "behaviour, change it to %r" % path,
            FutureWarning, stacklevel=3
            )
    return path

class ElementTree:
    def __init__(self, element=None, file=None):
        self._root = element
        if file:
            self.parse(file)

    def getroot(self):
        return self._root

    def _setroot(self, element):
        self._root = element

    def parse(self, source, parser=None):
        close_source = False
        if not hasattr(source, "read"):
            source = open(source, "rb")
            close_source = True
        try:
            if parser is None:
                self._root = XMLParser()._parse_whole(source)
                return self._root
            while data := source.read(65536):
                parser.feed(data)
            self._root = parser.close()
            return self._root
        finally:
            if close_source:
                source.close()

    def iter(self, tag=None):
        return self._root.iter(tag)

    def find(self, path, namespaces=None):
        return self._root.find(_relative(path), namespaces)

    def findtext(self, path, default=None, namespaces=None):
        return self._root.findtext(_relative(path), default, namespaces)

    def findall(self, path, namespaces=None):
        return self._root.findall(_relative(path), namespaces)

    def iterfind(self, path, namespaces=None):
        return self._root.iterfind(_relative(path), namespaces)

    def write(self, file_or_filename,
              encoding=None,
              xml_declaration=None,
              default_namespace=None,
              method=None, *,
              short_empty_elements=True):
        if not method:
            method = "xml"
        elif method not in _serialize:
            raise ValueError("unknown method %r" % method)
        if not encoding:
            if method == "c14n":
                encoding = "utf-8"
            else:
                encoding = "us-ascii"
        write, declared_encoding, finish = _get_writer(file_or_filename, encoding)
        if finish is not None:
            parts = []
            write = parts.append
        try:
            if method == "xml" and (xml_declaration or
                    (xml_declaration is None and
                     encoding.lower() != "unicode" and
                     declared_encoding.lower() not in ("utf-8", "us-ascii"))):
                write("<?xml version='1.0' encoding='%s'?>\n" % (
                    declared_encoding,))
            if method == "text":
                _serialize_text(write, self._root)
            else:
                qnames, namespaces = _namespaces(self._root, default_namespace)
                serialize = _serialize[method]
                serialize(write, self._root, qnames, namespaces,
                          short_empty_elements=short_empty_elements)
        finally:
            if finish is not None:
                finish(parts)

    def write_c14n(self, file):
        return self.write(file, method="c14n")

def _get_writer(file_or_filename, encoding):
    try:
        write = file_or_filename.write
    except AttributeError:
        if encoding.lower() == "unicode":
            encoding = "utf-8"
        file = open(file_or_filename, "w", encoding=encoding,
                    errors="xmlcharrefreplace")
        def finish(parts):
            try:
                file.write("".join(parts))
            finally:
                file.close()
        return None, encoding, finish
    if encoding.lower() == "unicode":
        encoding = getattr(file_or_filename, "encoding", None) or "utf-8"
        return write, encoding, None
    "".encode(encoding)
    def finish(parts):
        data = "".join(parts).encode(encoding, "xmlcharrefreplace")
        while data:
            count = write(data)
            if not isinstance(file_or_filename, io.RawIOBase):
                break
            data = data[count or 0:]
    return None, encoding, finish

def _namespaces(elem, default_namespace=None):
    qnames = {None: None}

    namespaces = {}
    if default_namespace:
        namespaces[default_namespace] = ""

    def add_qname(qname):
        try:
            if qname[:1] == "{":
                uri, tag = qname[1:].rsplit("}", 1)
                prefix = namespaces.get(uri)
                if prefix is None:
                    prefix = _namespace_map.get(uri)
                    if prefix is None:
                        prefix = "ns%d" % len(namespaces)
                    if prefix != "xml":
                        namespaces[uri] = prefix
                if prefix:
                    qnames[qname] = "%s:%s" % (prefix, tag)
                else:
                    qnames[qname] = tag
            else:
                if default_namespace:
                    raise ValueError(
                        "cannot use non-qualified names with "
                        "default_namespace option"
                        )
                qnames[qname] = qname
        except TypeError:
            _raise_serialization_error(qname)

    for elem in elem.iter():
        tag = elem.tag
        if isinstance(tag, QName):
            if tag.text not in qnames:
                add_qname(tag.text)
        elif isinstance(tag, str):
            if tag not in qnames:
                add_qname(tag)
        elif tag is not None and tag is not Comment and tag is not PI:
            _raise_serialization_error(tag)
        for key, value in elem.items():
            if isinstance(key, QName):
                key = key.text
            if key not in qnames:
                add_qname(key)
            if isinstance(value, QName) and value.text not in qnames:
                add_qname(value.text)
        text = elem.text
        if isinstance(text, QName) and text.text not in qnames:
            add_qname(text.text)
    return qnames, namespaces

def _serialize_xml(write, elem, qnames, namespaces,
                   short_empty_elements, **kwargs):
    tag = elem.tag
    text = elem.text
    if tag is Comment:
        write("<!--%s-->" % text)
    elif tag is ProcessingInstruction:
        write("<?%s?>" % text)
    else:
        tag = qnames[tag]
        if tag is None:
            if text:
                write(_escape_cdata(text))
            for e in elem:
                _serialize_xml(write, e, qnames, None,
                               short_empty_elements=short_empty_elements)
        else:
            write("<" + tag)
            items = list(elem.items())
            if items or namespaces:
                if namespaces:
                    for v, k in sorted(namespaces.items(),
                                       key=lambda x: x[1]):
                        if k:
                            k = ":" + k
                        write(" xmlns%s=\"%s\"" % (
                            k,
                            _escape_attrib(v)
                            ))
                for k, v in items:
                    if isinstance(k, QName):
                        k = k.text
                    if isinstance(v, QName):
                        v = qnames[v.text]
                    else:
                        v = _escape_attrib(v)
                    write(" %s=\"%s\"" % (qnames[k], v))
            if text or len(elem) or not short_empty_elements:
                write(">")
                if text:
                    write(_escape_cdata(text))
                for e in elem:
                    _serialize_xml(write, e, qnames, None,
                                   short_empty_elements=short_empty_elements)
                write("</" + tag + ">")
            else:
                write(" />")
    if elem.tail:
        write(_escape_cdata(elem.tail))

HTML_EMPTY = {"area", "base", "basefont", "br", "col", "embed", "frame", "hr",
              "img", "input", "isindex", "link", "meta", "param", "source",
              "track", "wbr"}

def _serialize_html(write, elem, qnames, namespaces, **kwargs):
    tag = elem.tag
    text = elem.text
    if tag is Comment:
        write("<!--%s-->" % _escape_cdata(text))
    elif tag is ProcessingInstruction:
        write("<?%s?>" % _escape_cdata(text))
    else:
        tag = qnames[tag]
        if tag is None:
            if text:
                write(_escape_cdata(text))
            for e in elem:
                _serialize_html(write, e, qnames, None)
        else:
            write("<" + tag)
            items = list(elem.items())
            if items or namespaces:
                if namespaces:
                    for v, k in sorted(namespaces.items(),
                                       key=lambda x: x[1]):
                        if k:
                            k = ":" + k
                        write(" xmlns%s=\"%s\"" % (
                            k,
                            _escape_attrib(v)
                            ))
                for k, v in items:
                    if isinstance(k, QName):
                        k = k.text
                    if isinstance(v, QName):
                        v = qnames[v.text]
                    else:
                        v = _escape_attrib_html(v)
                    write(" %s=\"%s\"" % (qnames[k], v))
            write(">")
            ltag = tag.lower()
            if text:
                if ltag == "script" or ltag == "style":
                    write(text)
                else:
                    write(_escape_cdata(text))
            for e in elem:
                _serialize_html(write, e, qnames, None)
            if ltag not in HTML_EMPTY:
                write("</" + tag + ">")
    if elem.tail:
        write(_escape_cdata(elem.tail))

def _serialize_text(write, elem):
    for part in elem.itertext():
        write(part)
    if elem.tail:
        write(elem.tail)

_serialize = {
    "xml": _serialize_xml,
    "html": _serialize_html,
    "text": _serialize_text,
}

def register_namespace(prefix, uri):
    if re.match(r"ns\d+$", prefix):
        raise ValueError("Prefix format reserved for internal use")
    for k, v in list(_namespace_map.items()):
        if k == uri or v == prefix:
            del _namespace_map[k]
    _namespace_map[uri] = prefix

_namespace_map = {
    "http://www.w3.org/XML/1998/namespace": "xml",
    "http://www.w3.org/1999/xhtml": "html",
    "http://www.w3.org/1999/02/22-rdf-syntax-ns#": "rdf",
    "http://schemas.xmlsoap.org/wsdl/": "wsdl",
    "http://www.w3.org/2001/XMLSchema": "xs",
    "http://www.w3.org/2001/XMLSchema-instance": "xsi",
    "http://purl.org/dc/elements/1.1/": "dc",
}
register_namespace._namespace_map = _namespace_map

def _raise_serialization_error(text):
    raise TypeError(
        "cannot serialize %r (type %s)" % (text, type(text).__name__)
        )

def _escape_cdata(text):
    try:
        if "&" in text:
            text = text.replace("&", "&amp;")
        if "<" in text:
            text = text.replace("<", "&lt;")
        if ">" in text:
            text = text.replace(">", "&gt;")
        return text
    except (TypeError, AttributeError):
        _raise_serialization_error(text)

def _escape_attrib(text):
    try:
        if "&" in text:
            text = text.replace("&", "&amp;")
        if "<" in text:
            text = text.replace("<", "&lt;")
        if ">" in text:
            text = text.replace(">", "&gt;")
        if "\"" in text:
            text = text.replace("\"", "&quot;")
        if "\r" in text:
            text = text.replace("\r", "&#13;")
        if "\n" in text:
            text = text.replace("\n", "&#10;")
        if "\t" in text:
            text = text.replace("\t", "&#09;")
        return text
    except (TypeError, AttributeError):
        _raise_serialization_error(text)

def _escape_attrib_html(text):
    try:
        if "&" in text:
            text = text.replace("&", "&amp;")
        if ">" in text:
            text = text.replace(">", "&gt;")
        if "\"" in text:
            text = text.replace("\"", "&quot;")
        return text
    except (TypeError, AttributeError):
        _raise_serialization_error(text)

def tostring(element, encoding=None, method=None, *,
             xml_declaration=None, default_namespace=None,
             short_empty_elements=True):
    stream = io.StringIO() if encoding == 'unicode' else io.BytesIO()
    ElementTree(element).write(stream, encoding,
                               xml_declaration=xml_declaration,
                               default_namespace=default_namespace,
                               method=method,
                               short_empty_elements=short_empty_elements)
    return stream.getvalue()

class _ListDataStream(io.BufferedIOBase):
    def __init__(self, lst):
        self.lst = lst

    def writable(self):
        return True

    def seekable(self):
        return True

    def write(self, b):
        self.lst.append(b)

    def tell(self):
        return len(self.lst)

def tostringlist(element, encoding=None, method=None, *,
                 xml_declaration=None, default_namespace=None,
                 short_empty_elements=True):
    lst = []
    stream = _ListDataStream(lst)
    ElementTree(element).write(stream, encoding,
                               xml_declaration=xml_declaration,
                               default_namespace=default_namespace,
                               method=method,
                               short_empty_elements=short_empty_elements)
    return lst

def dump(elem):
    if not isinstance(elem, ElementTree):
        elem = ElementTree(elem)
    elem.write(sys.stdout, encoding="unicode")
    tail = elem.getroot().tail
    if not tail or tail[-1] != "\n":
        sys.stdout.write("\n")

def indent(tree, space="  ", level=0):
    if isinstance(tree, ElementTree):
        tree = tree.getroot()
    if level < 0:
        raise ValueError(f"Initial indentation level must be >= 0, got {level}")
    if not len(tree):
        return

    indentations = ["\n" + level * space]

    def _indent_children(elem, level):
        child_level = level + 1
        try:
            child_indentation = indentations[child_level]
        except IndexError:
            child_indentation = indentations[level] + space
            indentations.append(child_indentation)

        if not elem.text or not elem.text.strip():
            elem.text = child_indentation

        for child in elem:
            if len(child):
                _indent_children(child, child_level)
            if not child.tail or not child.tail.strip():
                child.tail = child_indentation

        if not child.tail.strip():
            child.tail = indentations[level]

    _indent_children(tree, 0)

def parse(source, parser=None):
    tree = ElementTree()
    tree.parse(source, parser)
    return tree

class IterParseIterator:
    def __init__(self, source, close_source, pullparser):
        self.root = None
        self._events = self._read(source, close_source, pullparser)

    def __iter__(self):
        return self

    def __next__(self):
        return next(self._events)

    def _read(self, source, close_source, pullparser):
        try:
            while True:
                yield from pullparser.read_events()
                data = source.read(16 * 1024)
                if not data:
                    break
                pullparser.feed(data)
            root = pullparser._close_and_return_root()
            yield from pullparser.read_events()
            self.root = root
        finally:
            if close_source:
                source.close()

def iterparse(source, events=None, parser=None):
    pullparser = XMLPullParser(events=events, _parser=parser)
    close_source = not hasattr(source, "read")
    if close_source:
        source = open(source, "rb")
    return IterParseIterator(source, close_source, pullparser)

class XMLPullParser:
    def __init__(self, events=None, *, _parser=None):
        # Only this class needs it, and it is slow to load.
        from collections import deque
        self._events_queue = deque()
        self._parser = _parser or XMLParser(target=TreeBuilder())
        if events is None:
            events = ("end",)
        self._parser._setevents(self._events_queue, events)

    def feed(self, data):
        if self._parser is None:
            raise ValueError("feed() called after end of stream")
        if data:
            try:
                self._parser.feed(data)
            except SyntaxError as exc:
                self._events_queue.append(exc)

    def _close_and_return_root(self):
        root = self._parser.close()
        self._parser = None
        return root

    def close(self):
        self._close_and_return_root()

    def read_events(self):
        events = self._events_queue
        while events:
            event = events.popleft()
            if isinstance(event, Exception):
                raise event
            else:
                yield event

    def flush(self):
        if self._parser is None:
            raise ValueError("flush() called after end of stream")
        self._parser.flush()

def XML(text, parser=None):
    if not parser:
        parser = XMLParser(target=TreeBuilder())
    parser.feed(text)
    return parser.close()

def XMLID(text, parser=None):
    if not parser:
        parser = XMLParser(target=TreeBuilder())
    parser.feed(text)
    tree = parser.close()
    ids = {}
    for elem in tree.iter():
        id = elem.get("id")
        if id:
            ids[id] = elem
    return tree, ids

fromstring = XML

def fromstringlist(sequence, parser=None):
    if not parser:
        parser = XMLParser(target=TreeBuilder())
    for text in sequence:
        parser.feed(text)
    return parser.close()

class TreeBuilder:
    def __init__(self, element_factory=None, *,
                 comment_factory=None, pi_factory=None,
                 insert_comments=False, insert_pis=False):
        self._kipferl_factory = element_factory
        self._kipferl_comment_factory = comment_factory or Comment
        self._kipferl_pi_factory = pi_factory or ProcessingInstruction
        self._kipferl_insert_comments = insert_comments
        self._kipferl_insert_pis = insert_pis
        self._kipferl_report = None
        self._kipferl_events = ()
        self._kipferl_data = []
        self._kipferl_stack = []
        self._kipferl_this = self._kipferl_root = self._kipferl_last = self._kipferl_tail = None

    def close(self):
        return self._kipferl_root

    def _kipferl_flush(self):
        text = "".join(self._kipferl_data)
        self._kipferl_data.clear()
        if self._kipferl_tail is not None:
            node = self._kipferl_tail
            node.tail = text if node.tail is None else node.tail + text
        elif self._kipferl_last is not None:
            node = self._kipferl_last
            node.text = text if node.text is None else node.text + text

    def data(self, data, /):
        self._kipferl_data.append(data)

    def start(self, tag, attrs, /):
        if not isinstance(attrs, dict):
            raise TypeError(f"start() argument 2 must be dict, not {_name(attrs)}")
        if self._kipferl_data:
            self._kipferl_flush()
        node = (self._kipferl_factory or Element)(tag, attrs)
        if self._kipferl_this is not None:
            self._kipferl_this.append(node)
        elif self._kipferl_root is not None:
            raise ParseError("multiple elements on top level")
        else:
            self._kipferl_root = node
        self._kipferl_stack.append(self._kipferl_this)
        self._kipferl_this = self._kipferl_last = node
        self._kipferl_tail = None
        if "start" in self._kipferl_events:
            self._kipferl_report(("start", node))
        return node

    def end(self, tag, /):
        if self._kipferl_data:
            self._kipferl_flush()
        if not self._kipferl_stack:
            raise IndexError("pop from empty stack")
        node = self._kipferl_last = self._kipferl_tail = self._kipferl_this
        self._kipferl_this = self._kipferl_stack.pop()
        if "end" in self._kipferl_events:
            self._kipferl_report(("end", node))
        return node

    def comment(self, text, /):
        return self._kipferl_single("comment", self._kipferl_comment_factory(text),
                            self._kipferl_insert_comments)

    def pi(self, target, text=None, /):
        return self._kipferl_single("pi", self._kipferl_pi_factory(target, text), self._kipferl_insert_pis)

    def _kipferl_single(self, event, node, insert):
        if self._kipferl_data:
            self._kipferl_flush()
        if insert and self._kipferl_this is not None:
            self._kipferl_this.append(node)
            self._kipferl_tail = node
        if event in self._kipferl_events:
            self._kipferl_report((event, node))
        return node

_ERRORS = {
    2: "syntax error",
    3: "no element found",
    4: "not well-formed (invalid token)",
    5: "unclosed token",
    6: "partial character",
    7: "mismatched tag",
    8: "duplicate attribute",
    9: "junk after document element",
    10: "illegal parameter entity reference",
    11: "undefined entity",
    12: "recursive entity reference",
    13: "asynchronous entity",
    14: "reference to invalid character number",
    15: "reference to binary entity",
    16: "reference to external entity in attribute",
    17: "XML or text declaration not at start of entity",
    19: "encoding specified in XML declaration is incorrect",
    20: "unclosed CDATA section",
    27: "unbound prefix",
    28: "must not undeclare prefix",
    30: "XML declaration not well-formed",
    32: "illegal character(s) in public id",
    36: "parsing finished",
    38: "reserved prefix (xml) must not be undeclared or bound to another "
        "namespace name",
    39: "reserved prefix (xmlns) must not be declared or undeclared",
    40: "prefix must not be bound to one of the reserved namespace names",
    43: "limit on input amplification factor (from DTD and entities) breached",
}

def _parse_error(message, code, line, column):
    error = ParseError(f"{message}: line {line}, column {column}")
    error.code = code
    error.position = line, column
    return error

# The order is the one of the numbers of the events.
_HANDLERS = "start", "end", "data", "comment", "pi", "start_ns", "end_ns", "doctype"

class XMLParser:
    version = "Expat 2.8.4"

    def __init__(self, *, target=None, encoding=None):
        if encoding is not None and not isinstance(encoding, str):
            raise TypeError("XMLParser() argument 'encoding' must be str or None, "
                            f"not {type(encoding).__name__}")
        if target is None:
            target = TreeBuilder()
        self.target = target
        self.entity = {}
        self._kipferl_encoding = encoding
        self._kipferl_is_tree = type(target) is TreeBuilder
        self._kipferl_handlers = [getattr(target, name, None) for name in _HANDLERS]
        _, _, _, comment, pi, start_ns, end_ns, doctype = self._kipferl_handlers
        if self._kipferl_is_tree:
            wants = 1 * bool(target._kipferl_insert_comments) + 2 * bool(target._kipferl_insert_pis)
        else:
            wants = (1 * (comment is not None) + 2 * (pi is not None) +
                     4 * (start_ns is not None or end_ns is not None) + 16)
        if doctype is not None or hasattr(self, "doctype"):
            wants += 8
        self._kipferl_expat = _new_parser(wants)

    def _setevents(self, events_queue, events_to_report, /):
        target = self.target
        if not self._kipferl_is_tree:
            raise TypeError("event handling only supported for "
                            "ElementTree.TreeBuilder targets")
        try:
            names = list(events_to_report)
        except TypeError:
            raise TypeError("events must be a sequence") from None
        for name in names:
            if not isinstance(name, str):
                raise ValueError("invalid events sequence")
            if name not in ("start", "end", "start-ns", "end-ns", "comment", "pi"):
                raise ValueError("unknown event '%s'" % name)
        target._kipferl_report = events_queue.append
        target._kipferl_events = names
        _want(self._kipferl_expat,
              1 * bool("comment" in names or target._kipferl_insert_comments) +
              2 * bool("pi" in names or target._kipferl_insert_pis) +
              4 * ("start-ns" in names or "end-ns" in names))

    def _kipferl_build(self, events):
        # The same as the methods of TreeBuilder, without their calls.
        builder = self.target
        data = builder._kipferl_data
        stack = builder._kipferl_stack
        reported = builder._kipferl_events
        is_quick = not reported and builder._kipferl_factory is None
        for kind, first, second in events:
            if kind == 2:
                data.append(first)
            elif kind == 0:
                if not is_quick or builder._kipferl_this is None:
                    builder.start(first, second)
                    continue
                if data:
                    builder._kipferl_flush()
                node = Element(first)
                node.attrib = second
                this = builder._kipferl_this
                this._kipferl_children.append(node)
                stack.append(this)
                builder._kipferl_this = builder._kipferl_last = node
                builder._kipferl_tail = None
            elif kind == 1:
                builder.end(first)
            elif kind == 3:
                builder.comment(first)
            elif kind == 4:
                builder.pi(first, second)
            elif kind == 5:
                if "start-ns" in reported:
                    builder._kipferl_report(("start-ns", (first, second)))
            elif kind == 6:
                if "end-ns" in reported:
                    builder._kipferl_report(("end-ns", None))
            else:
                self._kipferl_special(kind, first, second)

    def _kipferl_special(self, kind, first, second):
        if kind == 8:
            try:
                value = self.entity[first]
            except KeyError:
                raise _parse_error(f"undefined entity &{first};", 11,
                                   *second) from None
            handler = self._kipferl_handlers[2]
            if handler is not None:
                handler(value)
        elif self._kipferl_handlers[7] is not None:
            self._kipferl_handlers[7](first, *second)
        else:
            warnings.warn(
                "The doctype() method of XMLParser is ignored.  "
                "Define doctype() method on the TreeBuilder target.",
                RuntimeWarning)

    def _kipferl_read(self, data, encoding, is_final=False, is_patient=True):
        events, failure = _parse(self._kipferl_expat, data, encoding, is_final, is_patient)
        if self._kipferl_is_tree:
            self._kipferl_build(events)
        else:
            handlers = self._kipferl_handlers
            for kind, first, second in events:
                if kind > 6:
                    self._kipferl_special(kind, first, second)
                    continue
                handler = handlers[kind]
                if handler is None:
                    continue
                if second is None:
                    handler(first)
                else:
                    handler(first, second)
        if failure is not None:
            raise _parse_error(_ERRORS[failure[0]], *failure)

    def feed(self, data, /):
        if isinstance(data, str):
            self._kipferl_read(data.encode(), "utf-8")
        else:
            self._kipferl_read(data, self._kipferl_encoding)

    def close(self):
        self._kipferl_read(b"", self._kipferl_encoding, True)
        try:
            close = self.target.close
        except AttributeError:
            return None
        return close()

    def flush(self):
        self._kipferl_read(b"", self._kipferl_encoding, False, False)

    def _parse_whole(self, file, /):
        read = file.read
        while True:
            data = read(64 * 1024)
            if isinstance(data, str):
                data = data.encode("utf-8", "surrogatepass")
            elif not isinstance(data, bytes):
                break
            if not data:
                break
            self._kipferl_read(data, self._kipferl_encoding)
        return self.close()

def canonicalize(xml_data=None, *, out=None, from_file=None, **options):
    if xml_data is None and from_file is None:
        raise ValueError("Either 'xml_data' or 'from_file' must be provided as input")
    sio = None
    if out is None:
        sio = out = io.StringIO()

    parser = XMLParser(target=C14NWriterTarget(out.write, **options))

    if xml_data is not None:
        parser.feed(xml_data)
        parser.close()
    elif from_file is not None:
        parse(from_file, parser=parser)

    return sio.getvalue() if sio is not None else None

_looks_like_prefix_name = re.compile(r'^\w+:\w+$', re.UNICODE).match

class C14NWriterTarget:
    def __init__(self, write, *,
                 with_comments=False, strip_text=False, rewrite_prefixes=False,
                 qname_aware_tags=None, qname_aware_attrs=None,
                 exclude_attrs=None, exclude_tags=None):
        self._write = write
        self._data = []
        self._with_comments = with_comments
        self._strip_text = strip_text
        self._exclude_attrs = set(exclude_attrs) if exclude_attrs else None
        self._exclude_tags = set(exclude_tags) if exclude_tags else None

        self._rewrite_prefixes = rewrite_prefixes
        if qname_aware_tags:
            self._qname_aware_tags = set(qname_aware_tags)
        else:
            self._qname_aware_tags = None
        if qname_aware_attrs:
            self._find_qname_aware_attrs = set(qname_aware_attrs).intersection
        else:
            self._find_qname_aware_attrs = None

        self._declared_ns_stack = [[
            ("http://www.w3.org/XML/1998/namespace", "xml"),
        ]]
        self._ns_stack = []
        if not rewrite_prefixes:
            self._ns_stack.append(list(_namespace_map.items()))
        self._ns_stack.append([])
        self._prefix_map = {}
        self._preserve_space = [False]
        self._pending_start = None
        self._root_seen = False
        self._root_done = False
        self._ignored_depth = 0

    def _iter_namespaces(self, ns_stack, _reversed=reversed):
        for namespaces in _reversed(ns_stack):
            if namespaces:
                yield from namespaces

    def _resolve_prefix_name(self, prefixed_name):
        prefix, name = prefixed_name.split(':', 1)
        for uri, p in self._iter_namespaces(self._ns_stack):
            if p == prefix:
                return f'{{{uri}}}{name}'
        raise ValueError(f'Prefix {prefix} of QName "{prefixed_name}" is not declared in scope')

    def _qname(self, qname, uri=None):
        if uri is None:
            uri, tag = qname[1:].rsplit('}', 1) if qname[:1] == '{' else ('', qname)
        else:
            tag = qname

        prefixes_seen = set()
        for u, prefix in self._iter_namespaces(self._declared_ns_stack):
            if u == uri and prefix not in prefixes_seen:
                return f'{prefix}:{tag}' if prefix else tag, tag, uri
            prefixes_seen.add(prefix)

        if self._rewrite_prefixes:
            if uri in self._prefix_map:
                prefix = self._prefix_map[uri]
            else:
                prefix = self._prefix_map[uri] = f'n{len(self._prefix_map)}'
            self._declared_ns_stack[-1].append((uri, prefix))
            return f'{prefix}:{tag}', tag, uri

        if not uri and '' not in prefixes_seen:
            return tag, tag, uri

        for u, prefix in self._iter_namespaces(self._ns_stack):
            if u == uri:
                self._declared_ns_stack[-1].append((uri, prefix))
                return f'{prefix}:{tag}' if prefix else tag, tag, uri

        if not uri:
            return tag, tag, uri

        raise ValueError(f'Namespace "{uri}" is not declared in scope')

    def data(self, data):
        if not self._ignored_depth:
            self._data.append(data)

    def _flush(self, _join_text=''.join):
        data = _join_text(self._data)
        del self._data[:]
        if self._strip_text and not self._preserve_space[-1]:
            data = data.strip()
        if self._pending_start is not None:
            args, self._pending_start = self._pending_start, None
            qname_text = data if data and _looks_like_prefix_name(data) else None
            self._start(*args, qname_text)
            if qname_text is not None:
                return
        if data and self._root_seen:
            self._write(_escape_cdata_c14n(data))

    def start_ns(self, prefix, uri):
        if self._ignored_depth:
            return
        if self._data:
            self._flush()
        self._ns_stack[-1].append((uri, prefix))

    def start(self, tag, attrs):
        if self._exclude_tags is not None and (
                self._ignored_depth or tag in self._exclude_tags):
            self._ignored_depth += 1
            return
        if self._data:
            self._flush()

        new_namespaces = []
        self._declared_ns_stack.append(new_namespaces)

        if self._qname_aware_tags is not None and tag in self._qname_aware_tags:
            self._pending_start = (tag, attrs, new_namespaces)
            return
        self._start(tag, attrs, new_namespaces)

    def _start(self, tag, attrs, new_namespaces, qname_text=None):
        if self._exclude_attrs is not None and attrs:
            attrs = {k: v for k, v in attrs.items() if k not in self._exclude_attrs}

        qnames = {tag, *attrs}
        resolved_names = {}

        if qname_text is not None:
            qname = resolved_names[qname_text] = self._resolve_prefix_name(qname_text)
            qnames.add(qname)
        if self._find_qname_aware_attrs is not None and attrs:
            qattrs = self._find_qname_aware_attrs(attrs)
            if qattrs:
                for attr_name in qattrs:
                    value = attrs[attr_name]
                    if _looks_like_prefix_name(value):
                        qname = resolved_names[value] = self._resolve_prefix_name(value)
                        qnames.add(qname)
            else:
                qattrs = None
        else:
            qattrs = None

        parse_qname = self._qname
        parsed_qnames = {n: parse_qname(n) for n in sorted(
            qnames, key=lambda n: n.split('}', 1))}

        if new_namespaces:
            attr_list = [
                ('xmlns:' + prefix if prefix else 'xmlns', uri)
                for uri, prefix in new_namespaces
            ]
            attr_list.sort()
        else:
            attr_list = []

        if attrs:
            for k, v in sorted(attrs.items()):
                if qattrs is not None and k in qattrs and v in resolved_names:
                    v = parsed_qnames[resolved_names[v]][0]
                attr_qname, attr_name, uri = parsed_qnames[k]
                attr_list.append((attr_qname if uri else attr_name, v))

        space_behaviour = attrs.get('{http://www.w3.org/XML/1998/namespace}space')
        self._preserve_space.append(
            space_behaviour == 'preserve' if space_behaviour
            else self._preserve_space[-1])

        write = self._write
        write('<' + parsed_qnames[tag][0])
        if attr_list:
            write(''.join([f' {k}="{_escape_attrib_c14n(v)}"' for k, v in attr_list]))
        write('>')

        if qname_text is not None:
            write(_escape_cdata_c14n(parsed_qnames[resolved_names[qname_text]][0]))

        self._root_seen = True
        self._ns_stack.append([])

    def end(self, tag):
        if self._ignored_depth:
            self._ignored_depth -= 1
            return
        if self._data:
            self._flush()
        self._write(f'</{self._qname(tag)[0]}>')
        self._preserve_space.pop()
        self._root_done = len(self._preserve_space) == 1
        self._declared_ns_stack.pop()
        self._ns_stack.pop()

    def comment(self, text):
        if not self._with_comments:
            return
        if self._ignored_depth:
            return
        if self._root_done:
            self._write('\n')
        elif self._root_seen and self._data:
            self._flush()
        self._write(f'<!--{_escape_cdata_c14n(text)}-->')
        if not self._root_seen:
            self._write('\n')

    def pi(self, target, data):
        if self._ignored_depth:
            return
        if self._root_done:
            self._write('\n')
        elif self._root_seen and self._data:
            self._flush()
        self._write(
            f'<?{target} {_escape_cdata_c14n(data)}?>' if data else f'<?{target}?>')
        if not self._root_seen:
            self._write('\n')

def _escape_cdata_c14n(text):
    try:
        if '&' in text:
            text = text.replace('&', '&amp;')
        if '<' in text:
            text = text.replace('<', '&lt;')
        if '>' in text:
            text = text.replace('>', '&gt;')
        if '\r' in text:
            text = text.replace('\r', '&#xD;')
        return text
    except (TypeError, AttributeError):
        _raise_serialization_error(text)

def _escape_attrib_c14n(text):
    try:
        if '&' in text:
            text = text.replace('&', '&amp;')
        if '<' in text:
            text = text.replace('<', '&lt;')
        if '"' in text:
            text = text.replace('"', '&quot;')
        if '\t' in text:
            text = text.replace('\t', '&#x9;')
        if '\n' in text:
            text = text.replace('\n', '&#xA;')
        if '\r' in text:
            text = text.replace('\r', '&#xD;')
        return text
    except (TypeError, AttributeError):
        _raise_serialization_error(text)
