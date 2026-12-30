use crate::native::{NativeModule, NativeModuleKind, Value, execute_inline_module};

#[cfg(not(kipferl_precompiled_stdlib))]
const SOURCE: &str = r#"
import io as _io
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

def _attribute(value, html):
    if html:
        value = _text(value).replace('&lt;', '<') if '<' in value else _text(value)
        return value.replace('"', '&quot;')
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

_PREFIXES = {
    'http://www.w3.org/XML/1998/namespace': 'xml',
    'http://www.w3.org/1999/xhtml': 'html',
    'http://www.w3.org/1999/02/22-rdf-syntax-ns#': 'rdf',
    'http://schemas.xmlsoap.org/wsdl/': 'wsdl',
    'http://www.w3.org/2001/XMLSchema': 'xs',
    'http://www.w3.org/2001/XMLSchema-instance': 'xsi',
    'http://purl.org/dc/elements/1.1/': 'dc',
}

_HTML_EMPTY = {'area', 'base', 'basefont', 'br', 'col', 'embed', 'frame', 'hr', 'img', 'input',
               'isindex', 'link', 'meta', 'param', 'source', 'track', 'wbr'}

def _names(root, default_namespace):
    """Return the written name of every tag and attribute, and the prefixes."""
    names = {None: None}
    namespaces = {default_namespace: ''} if default_namespace else {}

    def add(name):
        if name in names:
            return
        if not isinstance(name, str):
            raise TypeError(f'cannot serialize {name!r} (type {type(name).__name__})')
        if name[:1] != '{':
            if default_namespace:
                raise ValueError('cannot use non-qualified names with default_namespace option')
            names[name] = name
            return
        uri, tag = name[1:].rsplit('}', 1)
        prefix = namespaces.get(uri)
        if prefix is None:
            prefix = _PREFIXES.get(uri)
            if prefix is None:
                prefix = 'ns' + str(len(namespaces))
            if prefix != 'xml':
                namespaces[uri] = prefix
        names[name] = prefix + ':' + tag if prefix else tag

    def visit(element):
        add(element.tag)
        for key in element.attrib:
            add(key)
        for child in element._children:
            visit(child)

    visit(root)
    return names, namespaces

def _write(write, element, names, namespaces, html, short):
    tag = names[element.tag]
    text = element.text
    if tag is None:
        if text:
            write(_text(text))
        for child in element._children:
            _write(write, child, names, None, html, short)
    else:
        write('<' + tag)
        if namespaces:
            for uri, prefix in sorted(namespaces.items(), key=lambda item: item[1]):
                write(' xmlns' + (':' + prefix if prefix else '') + '="' + _attribute(uri, False) + '"')
        for key, value in element.attrib.items():
            write(' ' + names[key] + '="' + _attribute(value, html) + '"')
        if html or text or element._children or not short:
            write('>')
            name = tag.lower()
            if text:
                write(text if html and name in ('script', 'style') else _text(text))
            for child in element._children:
                _write(write, child, names, None, html, short)
            if not html or name not in _HTML_EMPTY:
                write('</' + tag + '>')
        else:
            write(' />')
    if element.tail:
        write(_text(element.tail))

def _write_text(write, element):
    if element.text:
        write(element.text)
    for child in element._children:
        _write_text(write, child)
    if element.tail:
        write(element.tail)

def _serialize(root, encoding, declared, declaration, default_namespace, method, short):
    if method not in ('xml', 'html', 'text'):
        raise ValueError(f'unknown method {method!r}')
    pieces = []
    write = pieces.append
    if method == 'xml' and (declaration or declaration is None and encoding != 'unicode'
                            and declared.lower() not in ('utf-8', 'us-ascii')):
        write(f"<?xml version='1.0' encoding='{declared}'?>\n")
    if method == 'text':
        _write_text(write, root)
    else:
        names, namespaces = _names(root, default_namespace)
        _write(write, root, names, namespaces, method == 'html', short)
    return ''.join(pieces)

def tostring(element, encoding=None, method=None, *, xml_declaration=None,
             default_namespace=None, short_empty_elements=True):
    stream = _io.StringIO() if encoding == 'unicode' else _io.BytesIO()
    ElementTree(element).write(stream, encoding, xml_declaration, default_namespace, method,
                               short_empty_elements=short_empty_elements)
    return stream.getvalue()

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

    def write(self, file_or_filename, encoding=None, xml_declaration=None,
              default_namespace=None, method=None, *, short_empty_elements=True):
        file = file_or_filename
        encoding = encoding or 'us-ascii'
        is_file = hasattr(file, 'write')
        as_text = encoding.lower() == 'unicode'
        declared = encoding
        if as_text:
            declared = is_file and getattr(file, 'encoding', None) or 'utf-8'
        value = _serialize(self._root, encoding.lower(), declared, xml_declaration,
                           default_namespace, method or 'xml', short_empty_elements)
        # Nothing is written for an empty text, not even a byte order mark.
        if value and not (as_text and is_file):
            value = value.encode(declared, 'xmlcharrefreplace')
        if is_file:
            if value:
                file.write(value)
        else:
            with open(file, 'wb') as stream:
                stream.write(value or b'')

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
