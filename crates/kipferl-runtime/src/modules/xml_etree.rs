use crate::native::{NativeModule, NativeModuleKind, Value, execute_inline_module};

#[cfg(not(kipferl_precompiled_stdlib))]
const SOURCE: &str = r#"
import re as _re

class Element:
    def __init__(self, tag, attrib=None, **extra):
        self.tag = tag
        self.attrib = {} if attrib is None else dict(attrib)
        for key, value in extra.items():
            self.attrib[key] = value
        self.text = None
        self.tail = None
        self._children = []

    def append(self, element):
        self._children.append(element)

    def __iter__(self):
        return iter(self._children)

def SubElement(parent, tag, attrib=None, **extra):
    child = Element(tag, attrib, **extra)
    parent.append(child)
    return child

def _text(value):
    if not isinstance(value, str):
        raise TypeError(f'cannot serialize {value!r} (type {type(value).__name__})')
    return value.replace('&', '&amp;').replace('<', '&lt;').replace('>', '&gt;')

def _attribute(value):
    value = _text(value).replace('"', '&quot;')
    return value.replace('\r', '&#13;').replace('\n', '&#10;').replace('\t', '&#09;')

_ENTITIES = {'lt': '<', 'gt': '>', 'quot': '"', 'apos': "'", 'amp': '&'}

def _unescape(value):
    if '&' not in value:
        return value
    parts = value.split('&')
    result = [parts[0]]
    for part in parts[1:]:
        name, separator, rest = part.partition(';')
        if not separator or not name:
            raise ValueError('not well-formed (invalid token)')
        if name.startswith('#x'):
            result.append(chr(int(name[2:], 16)))
        elif name.startswith('#'):
            result.append(chr(int(name[1:])))
        elif name in _ENTITIES:
            result.append(_ENTITIES[name])
        else:
            raise ValueError(f'undefined entity: &{name};')
        result.append(rest)
    return ''.join(result)

def _serialize(element):
    pieces = []
    _write(element, pieces.append)
    return ''.join(pieces)

def _write(element, write):
    write('<' + element.tag)
    for key, value in element.attrib.items():
        write(' ' + key + '="' + _attribute(value) + '"')
    if element.text or element._children:
        write('>')
        if element.text:
            write(_text(element.text))
        for child in element._children:
            _write(child, write)
        write('</' + element.tag + '>')
    else:
        write(' />')
    if element.tail:
        write(_text(element.tail))

def _ascii(value):
    return ''.join([char if ord(char) < 128 else '&#' + str(ord(char)) + ';' for char in value])

def tostring(element, encoding='us-ascii', method='xml'):
    value = _serialize(element)
    if encoding == 'unicode':
        return value
    name = encoding.lower()
    if name == 'us-ascii':
        return _ascii(value).encode()
    if name == 'utf-8':
        return value.encode()
    raise ValueError(f'unsupported encoding: {encoding}')

_TOKEN = _re.compile(
    r"""(?P<skip><!--.*?-->|<\?.*?\?>|<!DOCTYPE[^\[>]*>)|<!\[CDATA\[(?P<data>.*?)\]\]>|(?P<text>[^<]+)"""
    r"""|</(?P<end>[^\s<>]+)\s*>"""
    r"""|<(?P<tag>[^\s<>/!?"'=]+)(?P<attributes>(?:\s+[^\s<>/"'=]+\s*=\s*(?:"[^"<]*"|'[^'<]*'))*)\s*(?P<empty>/?)>"""
    # A token that never ends takes the rest, so that nothing searches it again.
    r"""|(?P<bad>.+)""",
    _re.S)
_ATTRIBUTE = _re.compile(r"""([^\s=]+)\s*=\s*(?:"([^"]*)"|'([^']*)')""")

def _attributes(text):
    attributes = {}
    for match in _ATTRIBUTE.finditer(text):
        key, double, single = match.groups()
        if key in attributes:
            raise ValueError('duplicate attribute')
        attributes[key] = _unescape(single if double is None else double)
    return attributes

def fromstring(text, parser=None):
    if not isinstance(text, str):
        text = text.decode()
    root = None
    last = None
    parents = []

    # The text since the last tag. Comments and CDATA sections divide it.
    pieces = []

    def add(value):
        if parents:
            pieces.append(value)
        elif value.strip():
            raise ValueError('syntax error' if root is None else 'junk after document element')

    def flush():
        if pieces:
            value = ''.join(pieces) or None
            pieces.clear()
            if last is None:
                parents[-1].text = value
            else:
                last.tail = value

    for match in _TOKEN.finditer(text):
        if match['text'] is not None:
            add(_unescape(match['text']))
        elif match['data'] is not None:
            add(match['data'])
        elif match['end'] is not None:
            if not parents or parents[-1].tag != match['end']:
                raise ValueError('mismatched tag')
            flush()
            last = parents.pop()
        elif match['tag'] is not None:
            flush()
            element = Element(match['tag'], _attributes(match['attributes']))
            if parents:
                parents[-1].append(element)
            elif root is None:
                root = element
            else:
                raise ValueError('junk after document element')
            if match['empty']:
                last = element
            else:
                parents.append(element)
                last = None
        elif match['bad'] is not None:
            raise ValueError('not well-formed (invalid token)')
    if parents:
        raise ValueError('unclosed element')
    if root is None:
        raise ValueError('no element found')
    return root

XML = fromstring

class ElementTree:
    def __init__(self, element=None, file=None):
        if file is not None:
            element = parse(file).getroot()
        self._root = element

    def getroot(self):
        return self._root

    def write(self, file, encoding='us-ascii', xml_declaration=None, default_namespace=None, method='xml'):
        value = _serialize(self._root)
        if encoding.lower() == 'us-ascii':
            value = _ascii(value)
        if hasattr(file, 'write'):
            file.write(value)
            return None
        stream = open(file, 'w')
        stream.write(value)
        stream.close()
        return None

def parse(source, parser=None):
    if hasattr(source, 'read'):
        text = source.read()
    else:
        stream = open(source, 'r')
        text = stream.read()
        stream.close()
    return ElementTree(fromstring(text, parser))
"#;

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"xml.etree.ElementTree",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

fn initialize(module: Value) {
    assert!(
        execute_inline_module!(module, "inline/xml_etree.rs#SOURCE", SOURCE),
        "embedded ElementTree module"
    );
}
