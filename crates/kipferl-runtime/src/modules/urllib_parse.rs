use std::ffi::c_int;

use kipferl_pocketpy_sys as ffi;

use crate::native::{
    Arguments, NativeModule, NativeModuleKind, NativeSignature, Value, execute_inline_module,
    return_string, type_error,
};

const SIGNATURES: &[NativeSignature] = &[
    NativeSignature {
        signature: c"quote(string, safe='/')",
        callback: quote,
    },
    NativeSignature {
        signature: c"unquote(string)",
        callback: unquote,
    },
];

#[cfg(not(kipferl_precompiled_stdlib))]
const SOURCE: &str = r"
class ParseResult:
    def __init__(self, scheme, netloc, path, params, query, fragment):
        self.scheme = scheme
        self.netloc = netloc
        self.path = path
        self.params = params
        self.query = query
        self.fragment = fragment

    def __getitem__(self, i):
        return (self.scheme, self.netloc, self.path, self.params, self.query, self.fragment)[i]

    def __iter__(self):
        return iter((self.scheme, self.netloc, self.path, self.params, self.query, self.fragment))

# The functions below follow Lib/urllib/parse.py of CPython 3.12. Copyright (c)
# 2001-2023 Python Software Foundation; All Rights Reserved. See
# python/LICENSE-PSF.txt.

_uses_relative = ('', 'ftp', 'http', 'gopher', 'nntp', 'imap', 'wais', 'file', 'https', 'shttp', 'mms',
                  'prospero', 'rtsp', 'rtsps', 'rtspu', 'sftp', 'svn', 'svn+ssh', 'ws', 'wss')
_uses_netloc = ('', 'ftp', 'http', 'gopher', 'nntp', 'telnet', 'imap', 'wais', 'file', 'mms', 'https', 'shttp',
                'snews', 'prospero', 'rtsp', 'rtsps', 'rtspu', 'rsync', 'svn', 'svn+ssh', 'sftp', 'nfs', 'git',
                'git+ssh', 'ws', 'wss', 'itms-services')
_uses_params = ('', 'ftp', 'hdl', 'prospero', 'http', 'imap', 'https', 'shttp', 'rtsp', 'rtsps', 'rtspu', 'sip',
                'sips', 'mms', 'sftp', 'tel')
_scheme_chars = 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789+-.'
_control_or_space = ''.join([chr(code) for code in range(33)])

def _split_params(url):
    last = url.split('/')[-1]
    if ';' not in last:
        return url, ''
    index = len(url) - len(last) + len(last.split(';', 1)[0])
    return url[:index], url[index + 1:]

def _split(url, scheme, allow_fragments):
    if not isinstance(url, str):
        raise TypeError(f'the URL must be a str, not {type(url).__name__}')
    url = url.lstrip(_control_or_space)
    for char in '\t\r\n':
        url = url.replace(char, '')
    netloc = query = fragment = ''
    index = url.find(':')
    if index > 0 and url[0].isascii() and url[0].isalpha():
        if all([char in _scheme_chars for char in url[:index]]):
            scheme, url = url[:index].lower(), url[index + 1:]
    if url[:2] == '//':
        rest = url[2:]
        netloc = rest
        for char in '/?#':
            netloc = netloc.split(char, 1)[0]
        url = rest[len(netloc):]
        if ('[' in netloc) != (']' in netloc):
            raise ValueError('Invalid IPv6 URL')
    if allow_fragments and '#' in url:
        url, fragment = url.split('#', 1)
    if '?' in url:
        url, query = url.split('?', 1)
    return scheme, netloc, url, query, fragment

def urlparse(url, scheme='', allow_fragments=True):
    scheme, netloc, path, query, fragment = _split(url, scheme, allow_fragments)
    params = ''
    if scheme in _uses_params and ';' in path:
        path, params = _split_params(path)
    return ParseResult(scheme, netloc, path, params, query, fragment)

def urlunparse(components):
    scheme, netloc, url, params, query, fragment = components
    if params:
        url = url + ';' + params
    if netloc:
        if url and url[:1] != '/':
            url = '/' + url
        url = '//' + netloc + url
    elif url[:2] == '//':
        url = '//' + url
    elif scheme and scheme in _uses_netloc and (not url or url[:1] == '/'):
        url = '//' + url
    if scheme:
        url = scheme + ':' + url
    if query:
        url = url + '?' + query
    if fragment:
        url = url + '#' + fragment
    return url

def urljoin(base, url, allow_fragments=True):
    if not base:
        return url
    if not url:
        return base
    bscheme, bnetloc, bpath, bparams, bquery, _ = urlparse(base, '', allow_fragments)
    scheme, netloc, path, params, query, fragment = urlparse(url, bscheme, allow_fragments)
    if scheme != bscheme or scheme not in _uses_relative:
        return url
    if scheme in _uses_netloc:
        if netloc:
            return urlunparse((scheme, netloc, path, params, query, fragment))
        netloc = bnetloc
    if not path and not params:
        path = bpath
        params = bparams
        if not query:
            query = bquery
        return urlunparse((scheme, netloc, path, params, query, fragment))
    base_parts = bpath.split('/')
    if base_parts[-1] != '':
        base_parts.pop()
    if path[:1] == '/':
        segments = path.split('/')
    else:
        segments = base_parts + path.split('/')
        segments = segments[:1] + [part for part in segments[1:-1] if part] + segments[1:][-1:]
    resolved = []
    for segment in segments:
        if segment == '..':
            if resolved:
                resolved.pop()
        elif segment != '.':
            resolved.append(segment)
    if segments[-1] in ('.', '..'):
        resolved.append('')
    return urlunparse((scheme, netloc, '/'.join(resolved) or '/', params, query, fragment))

def quote_plus(string, safe=''):
    if not isinstance(string, (str, bytes)):
        raise TypeError('quote_from_bytes() expected bytes')
    space = b' ' if isinstance(string, bytes) else ' '
    if space not in string:
        return quote(string, safe)
    return quote(string, safe + ' ').replace(' ', '+')

def unquote_plus(string):
    return unquote(string.replace('+', ' '))

def urlencode(query, doseq=False, safe='', encoding=None, errors=None, quote_via=quote_plus):
    if encoding not in (None, 'utf-8') or errors not in (None, 'strict'):
        raise NotImplementedError('urlencode() supports only UTF-8')

    def encode(value):
        return quote_via(value if isinstance(value, bytes) else str(value), safe)

    items = list(query.items()) if hasattr(query, 'items') else list(query)
    parts = []
    for key, value in items:
        values = [value]
        if doseq and not isinstance(value, (str, bytes)) and hasattr(value, '__len__'):
            values = value
        for item in values:
            parts.append(encode(key) + '=' + encode(item))
    return '&'.join(parts)
";

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"urllib.parse",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: SIGNATURES,
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

fn initialize(module: Value) {
    assert!(
        execute_inline_module!(module, "inline/urllib_parse.rs#SOURCE", SOURCE),
        "embedded urllib.parse module"
    );
}

unsafe extern "C" fn quote(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    let Some(input) = arguments.get(0).and_then(|value| {
        super::bytearray::buffer(value)
            .or_else(|| value.string().map(String::into_bytes))
    }) else {
        return type_error(c"quote_from_bytes() expected bytes");
    };
    let Some(safe) = arguments.get(1).and_then(Value::string) else {
        return type_error(c"safe must be a str");
    };
    let mut output = String::with_capacity(input.len());
    for byte in input {
        if byte.is_ascii_alphanumeric()
            || b"_.-~".contains(&byte)
            || safe.as_bytes().contains(&byte)
        {
            output.push(char::from(byte));
        } else {
            use std::fmt::Write as _;
            let _ = write!(output, "%{byte:02X}");
        }
    }
    return_string(&output)
}

unsafe extern "C" fn unquote(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    let Some(input) = arguments.get(0).and_then(Value::string) else {
        return type_error(c"unquote() requires a string");
    };
    let mut bytes = input.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    while let Some((&first, rest)) = bytes.split_first() {
        if first == b'%'
            && let [high, low, tail @ ..] = rest
            && let (Some(high), Some(low)) = (hex_value(*high), hex_value(*low))
        {
            output.push((high << 4) | low);
            bytes = tail;
            continue;
        }
        output.push(first);
        bytes = rest;
    }
    return_string(&String::from_utf8_lossy(&output))
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => byte.checked_sub(b'0'),
        b'a'..=b'f' => byte
            .checked_sub(b'a')
            .and_then(|digit| digit.checked_add(10)),
        b'A'..=b'F' => byte
            .checked_sub(b'A')
            .and_then(|digit| digit.checked_add(10)),
        _ => None,
    }
}
