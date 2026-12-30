//! `os.path`: the POSIX path functions of `CPython`'s `posixpath`.
//!
//! They work on the bytes of a `str` or `bytes` path, so both types behave the
//! same and lone surrogates from undecodable names survive.
use std::collections::HashMap;
use std::ffi::{CString, c_int};

use super::codec::{self, Encoding, Errors};
use super::filesystem_core::{encode_name, fspath, path_argument, settle, status};
use super::os_error::raise_errno;
use super::py_api::{
    Args, Obj, Py, PyResult, bind, builtin, callback, module, raise_named, type_error, value_error,
};
use super::stream::{file_status, last_error};
use crate::native::{Callback, NativeModule, NativeModuleKind, NativeSignature, Value};

const SIGNATURES: &[NativeSignature] = &[
    signature(c"join(path, *paths)", join),
    signature(c"split(path)", split),
    signature(c"splitext(path)", split_extension),
    signature(c"splitdrive(path)", split_drive),
    signature(c"splitroot(path)", split_root),
    signature(c"basename(path)", basename),
    signature(c"dirname(path)", dirname),
    signature(c"normpath(path)", normal_path),
    signature(c"normcase(path)", normal_case),
    signature(c"isabs(path)", is_absolute),
    signature(c"abspath(path)", absolute_path),
    signature(c"realpath(filename, *, strict=False)", real_path),
    signature(c"relpath(path, start=None)", relative_path),
    signature(c"commonprefix(paths)", common_prefix),
    signature(c"commonpath(paths)", common_path),
    signature(c"expanduser(path)", expand_user),
    signature(c"expandvars(path)", expand_variables),
    signature(c"exists(path)", exists),
    signature(c"lexists(path)", link_exists),
    signature(c"isfile(path)", is_file),
    signature(c"isdir(path)", is_directory),
    signature(c"islink(path)", is_link),
    signature(c"isjunction(path)", never),
    signature(c"ismount(path)", is_mount),
    signature(c"getsize(filename)", size),
    signature(c"getmtime(filename)", modified),
    signature(c"getatime(filename)", accessed),
    signature(c"getctime(filename)", changed),
    signature(c"samefile(f1, f2)", same_file),
    signature(c"sameopenfile(fp1, fp2)", same_open_file),
    signature(c"samestat(s1, s2)", same_status),
];

const fn signature(signature: &'static std::ffi::CStr, callback: Callback) -> NativeSignature {
    NativeSignature {
        signature,
        callback,
    }
}

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"posixpath",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: SIGNATURES,
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

fn initialize(_: Value) {
    let Some(path) = module(c"posixpath") else {
        return;
    };
    for (name, value) in [
        (c"curdir", "."),
        (c"pardir", ".."),
        (c"extsep", "."),
        (c"sep", "/"),
        (c"pathsep", ":"),
        (c"defpath", "/bin:/usr/bin"),
        (c"devnull", "/dev/null"),
    ] {
        let _ = path.set_dict(name, &Py::from(value));
    }
    let _ = path.set_dict(c"altsep", &Py::None);
    let _ = path.set_dict(
        c"supports_unicode_filenames",
        &Py::Bool(cfg!(target_os = "macos")),
    );
    // `realpath()` compares its argument `strict` with this object
    if let Some(Ok(mark)) = builtin(c"object").map(|class| class.call(&[])) {
        let _ = path.set_dict(c"ALLOW_MISSING", &mark.to_py());
    }
    // `genericpath` functions live in the same module here.
    bind(path, c"_kipferl_fspath(path)", file_system_path);
    bind(path, c"_kipferl_parse(paths)", parse);
    bind(path, c"_kipferl_less(first, second)", less);
}

// Whether one path sorts before another, compared name by name. UTF-8 keeps the
// order of code points.
callback!(less, |arguments| {
    let first = arguments.get(0)?.str_bytes().unwrap_or_default();
    let second = arguments.get(1)?.str_bytes().unwrap_or_default();
    let is_separator = |byte: &u8| *byte == SEPARATOR;
    Ok(Py::Bool(
        first.split(is_separator).lt(second.split(is_separator)),
    ))
});

// `pathlib` keeps a path as its root and its names without `.` and empty
// parts. Returns the text, the root and the names of the joined `paths`.
callback!(parse, |arguments| {
    let mut path: Vec<u8> = Vec::new();
    for piece in arguments.get(0)?.sequence().unwrap_or_default() {
        let piece = piece.str_bytes().unwrap_or_default();
        if piece.first() == Some(&SEPARATOR) {
            path.clear();
        } else if !path.is_empty() && path.last() != Some(&SEPARATOR) {
            path.push(SEPARATOR);
        }
        path.extend(piece);
    }
    let root = vec![SEPARATOR; root_length(&path)];
    let names: Vec<&[u8]> = pieces(&path)
        .into_iter()
        .filter(|part| *part != b".")
        .collect();
    let mut text = root.clone();
    text.extend(names.join(&SEPARATOR));
    if text.is_empty() {
        text.push(b'.');
    }
    Ok(Py::Tuple(vec![
        Py::Str(text),
        Py::Str(root),
        Py::List(names.iter().map(|name| Py::Str(name.to_vec())).collect()),
    ]))
});

callback!(file_system_path, |arguments| fspath(arguments.get(0)?)
    .map(Obj::to_py));

/// The text of a path in its own type.
struct Name {
    bytes: Vec<u8>,
    is_bytes: bool,
}

impl Name {
    fn new(value: Obj) -> PyResult<Self> {
        let path = fspath(value)?;
        Ok(path.str_bytes().map_or_else(
            || Self {
                bytes: path.bytes().unwrap_or_default(),
                is_bytes: true,
            },
            |bytes| Self {
                bytes,
                is_bytes: false,
            },
        ))
    }

    fn py(&self, bytes: &[u8]) -> Py {
        if self.is_bytes {
            Py::Bytes(bytes.to_vec())
        } else {
            Py::Str(bytes.to_vec())
        }
    }
}

fn first(arguments: &Args) -> PyResult<Name> {
    Name::new(arguments.get(0)?)
}

const SEPARATOR: u8 = b'/';

/// The index after the last slash.
fn tail_start(path: &[u8]) -> usize {
    path.iter()
        .rposition(|byte| *byte == SEPARATOR)
        .map_or(0, |index| index.saturating_add(1))
}

fn parts(path: &[u8]) -> (&[u8], &[u8]) {
    let (mut head, tail) = path
        .split_at_checked(tail_start(path))
        .unwrap_or((path, &[]));
    if head.iter().any(|byte| *byte != SEPARATOR) {
        while let Some((_, rest)) = head.split_last().filter(|(last, _)| **last == SEPARATOR) {
            head = rest;
        }
    }
    (head, tail)
}

/// Raise when `names` mixes `str` and `bytes`.
fn check_types(names: &[Name]) -> PyResult<()> {
    if names.iter().any(|name| name.is_bytes) && names.iter().any(|name| !name.is_bytes) {
        return Err(type_error("Can't mix strings and bytes in path components"));
    }
    Ok(())
}

callback!(join, |arguments| {
    let more = arguments.get(1)?.sequence().unwrap_or_default();
    let mut names = vec![first(arguments)?];
    for value in more {
        if !value.is_str() && !value.is_bytes() && value.lookup(c"__fspath__")?.is_none() {
            return Err(type_error(&format!(
                "join() argument must be str, bytes, or os.PathLike object, not '{}'",
                value.type_name()
            )));
        }
        names.push(Name::new(value)?);
    }
    check_types(&names)?;
    let mut path: Vec<u8> = Vec::new();
    for (index, name) in names.iter().enumerate() {
        if index == 0 || name.bytes.first() == Some(&SEPARATOR) {
            path.clear();
        } else if !path.is_empty() && path.last() != Some(&SEPARATOR) {
            path.push(SEPARATOR);
        }
        path.extend_from_slice(&name.bytes);
    }
    Ok(names.first().map_or(Py::None, |name| name.py(&path)))
});

callback!(split, |arguments| {
    let name = first(arguments)?;
    let (head, tail) = parts(&name.bytes);
    Ok(Py::Tuple(vec![name.py(head), name.py(tail)]))
});

/// The index of the extension's dot, or the length without one.
fn extension_start(path: &[u8]) -> usize {
    let start = tail_start(path);
    let Some(dot) = path.iter().rposition(|byte| *byte == b'.') else {
        return path.len();
    };
    // Leading dots belong to the name.
    let named = path
        .get(start..dot)
        .is_some_and(|name| name.iter().any(|byte| *byte != b'.'));
    if named { dot } else { path.len() }
}

callback!(split_extension, |arguments| {
    let name = first(arguments)?;
    let (root, extension) = name
        .bytes
        .split_at_checked(extension_start(&name.bytes))
        .unwrap_or((&name.bytes, &[]));
    Ok(Py::Tuple(vec![name.py(root), name.py(extension)]))
});

callback!(split_drive, |arguments| {
    let name = first(arguments)?;
    Ok(Py::Tuple(vec![name.py(b""), name.py(&name.bytes)]))
});

fn root_length(path: &[u8]) -> usize {
    match path.iter().take_while(|byte| **byte == SEPARATOR).count() {
        0 => 0,
        // POSIX gives exactly two leading slashes a meaning of their own.
        2 => 2,
        _ => 1,
    }
}

callback!(split_root, |arguments| {
    let name = first(arguments)?;
    let (root, tail) = name
        .bytes
        .split_at_checked(root_length(&name.bytes))
        .unwrap_or((&name.bytes, &[]));
    Ok(Py::Tuple(vec![name.py(b""), name.py(root), name.py(tail)]))
});

callback!(basename, |arguments| {
    let name = first(arguments)?;
    let start = tail_start(&name.bytes);
    Ok(name.py(name.bytes.get(start..).unwrap_or_default()))
});

callback!(dirname, |arguments| {
    let name = first(arguments)?;
    Ok(name.py(parts(&name.bytes).0))
});

pub fn normalize(path: &[u8]) -> Vec<u8> {
    if path.is_empty() {
        return b".".to_vec();
    }
    let root = root_length(path);
    let mut kept: Vec<&[u8]> = Vec::new();
    for part in path.split(|byte| *byte == SEPARATOR) {
        match part {
            b"" | b"." => {}
            b".." if kept.is_empty() && root > 0 => {}
            b".." if kept.last().is_some_and(|last| *last != b"..") => {
                kept.pop();
            }
            part => kept.push(part),
        }
    }
    let mut output = vec![SEPARATOR; root];
    output.extend(kept.join(&SEPARATOR));
    if output.is_empty() {
        output.push(b'.');
    }
    output
}

callback!(normal_path, |arguments| {
    let name = first(arguments)?;
    Ok(name.py(&normalize(&name.bytes)))
});

callback!(normal_case, |arguments| fspath(arguments.get(0)?)
    .map(Obj::to_py));

callback!(is_absolute, |arguments| Ok(Py::Bool(
    first(arguments)?.bytes.first() == Some(&SEPARATOR)
)));

/// The working directory in the form of `name`.
fn working_directory(is_bytes: bool) -> PyResult<Vec<u8>> {
    let directory =
        super::os::working_directory().map_err(|errno| raise_errno(errno, None, None))?;
    Ok(if is_bytes {
        directory
    } else {
        super::filesystem_core::decode_name(&directory)
    })
}

fn absolute(path: &[u8], is_bytes: bool) -> PyResult<Vec<u8>> {
    if path.first() == Some(&SEPARATOR) {
        return Ok(normalize(path));
    }
    let mut full = working_directory(is_bytes)?;
    full.push(SEPARATOR);
    full.extend_from_slice(path);
    Ok(normalize(&full))
}

callback!(absolute_path, |arguments| {
    let name = first(arguments)?;
    absolute(&name.bytes, name.is_bytes).map(|path| name.py(&path))
});

fn read_link(path: &[u8]) -> Result<Vec<u8>, c_int> {
    let path = CString::new(path).map_err(|_| libc::EINVAL)?;
    super::os::read_link(&path, libc::AT_FDCWD)
}

/// Which errors `realpath()` raises.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Strict {
    No,
    /// All but a missing file.
    AllowMissing,
    Yes,
}

impl Strict {
    const fn raises(self, errno: c_int) -> bool {
        match self {
            Self::No => false,
            Self::AllowMissing => errno != libc::ENOENT,
            Self::Yes => true,
        }
    }
}

enum Step {
    Name(Vec<u8>),
    /// The path so far is the target of this link.
    Resolved(Vec<u8>),
}

fn append(path: &mut Vec<u8>, name: &[u8]) {
    if !path.is_empty() && path.last() != Some(&SEPARATOR) {
        path.push(SEPARATOR);
    }
    path.extend_from_slice(name);
}

fn go_up(path: &mut Vec<u8>) {
    if path.is_empty() {
        path.extend_from_slice(b"..");
        return;
    }
    let (head, name) = parts(path);
    if name == b".." {
        append(path, b"..");
    } else {
        *path = head.to_vec();
    }
}

fn steps(path: &[u8]) -> impl Iterator<Item = Step> {
    path.split(|byte| *byte == SEPARATOR)
        .rev()
        .filter(|name| !matches!(*name, b"" | b"."))
        .map(|name| Step::Name(name.to_vec()))
}

/// Follow every link in `path`. The result can be relative and still contain `..`. An error has
/// the path that it is about.
fn resolve(path: &[u8], strict: Strict) -> Result<Vec<u8>, (c_int, Vec<u8>)> {
    let start = |path: &[u8], output: &mut Vec<u8>| {
        if path.first() == Some(&SEPARATOR) {
            *output = vec![SEPARATOR];
        }
    };
    let mut output = Vec::new();
    start(path, &mut output);
    let mut pending: Vec<Step> = steps(path).collect();
    // The target of every link so far, or None while it is being followed
    let mut links: HashMap<Vec<u8>, Option<Vec<u8>>> = HashMap::new();
    while let Some(step) = pending.pop() {
        let name = match step {
            Step::Resolved(link) => {
                links.insert(link, Some(output.clone()));
                continue;
            }
            Step::Name(name) if name == b".." => {
                go_up(&mut output);
                continue;
            }
            Step::Name(name) => name,
        };
        let mut candidate = output.clone();
        append(&mut candidate, &name);
        let target = match read_link(&candidate) {
            Ok(target) => target,
            // EINVAL: the path exists and is not a link.
            Err(errno) if errno != libc::EINVAL && strict.raises(errno) => {
                return Err((errno, candidate));
            }
            Err(_) => {
                output = candidate;
                continue;
            }
        };
        match links.get(&candidate) {
            Some(Some(resolved)) => output.clone_from(resolved),
            Some(None) if strict == Strict::No => {
                // A loop: the rest stays as it is.
                output = candidate;
                while let Some(step) = pending.pop() {
                    if let Step::Name(name) = step {
                        append(&mut output, &name);
                    }
                }
            }
            Some(None) => return Err((libc::ELOOP, candidate)),
            None => {
                links.insert(candidate.clone(), None);
                pending.push(Step::Resolved(candidate));
                start(&target, &mut output);
                pending.extend(steps(&target));
            }
        }
    }
    Ok(output)
}

callback!(real_path, |arguments| {
    let path = path_argument(arguments.get(0)?)?;
    let strict = arguments.get(1)?;
    let allow_missing = module(c"posixpath")
        .and_then(|path| path.dict_attribute(c"ALLOW_MISSING"))
        .is_some_and(|mark| strict.value().is_identical(mark.value()));
    let strict = if allow_missing {
        Strict::AllowMissing
    } else if strict.truthy()? {
        Strict::Yes
    } else {
        Strict::No
    };
    match resolve(&path.bytes, strict) {
        Ok(resolved) => Ok(path.result(&absolute(&resolved, path.is_bytes())?)),
        Err((errno, at)) => Err(raise_errno(errno, Some(path.result(&at)), None)),
    }
});

fn pieces(path: &[u8]) -> Vec<&[u8]> {
    path.split(|byte| *byte == SEPARATOR)
        .filter(|part| !part.is_empty())
        .collect()
}

callback!(relative_path, |arguments| {
    let name = first(arguments)?;
    if name.bytes.is_empty() {
        return Err(value_error("no path specified"));
    }
    let start = match arguments.some(1) {
        Some(start) => {
            let start = Name::new(start)?;
            let both = [name, start];
            check_types(&both)?;
            let [name, start] = both;
            let base = absolute(&start.bytes, start.is_bytes)?;
            return relative(&name, &base);
        }
        None => working_directory(name.is_bytes)?,
    };
    relative(&name, &normalize(&start))
});

fn relative(name: &Name, start: &[u8]) -> PyResult<Py> {
    let path = absolute(&name.bytes, name.is_bytes)?;
    let (from, to) = (pieces(start), pieces(&path));
    let common = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let mut parts: Vec<&[u8]> = vec![b".."; from.len().saturating_sub(common)];
    parts.extend(to.iter().skip(common));
    if parts.is_empty() {
        parts.push(b".");
    }
    Ok(name.py(&parts.join(&SEPARATOR)))
}

callback!(common_prefix, |arguments| {
    let given = arguments.get(0)?;
    let Some(values) = given.sequence() else {
        return Err(type_error("commonprefix() needs a list or tuple"));
    };
    if values.is_empty() {
        return Ok(Py::from(""));
    }
    if values.iter().any(|value| value.sequence().is_some()) {
        let lists: Vec<Vec<Obj>> = values.iter().filter_map(Obj::sequence).collect();
        let mut common = Vec::new();
        'items: for (index, item) in lists.first().into_iter().flatten().enumerate() {
            for other in &lists {
                let Some(value) = other.get(index) else {
                    break 'items;
                };
                if value.str_bytes() != item.str_bytes() || value.bytes() != item.bytes() {
                    break 'items;
                }
            }
            common.push(item.to_py());
        }
        return Ok(Py::List(common));
    }
    let names = given.map_items(Name::new).transpose()?.unwrap_or_default();
    check_types(&names)?;
    let Some(first) = names.first() else {
        return Ok(Py::from(""));
    };
    let mut length = names
        .iter()
        .map(|name| {
            name.bytes
                .iter()
                .zip(&first.bytes)
                .take_while(|(a, b)| a == b)
                .count()
        })
        .min()
        .unwrap_or(0);
    // Never cut a character in half.
    while !first.is_bytes
        && first
            .bytes
            .get(length)
            .is_some_and(|byte| byte & 0xC0 == 0x80)
    {
        length = length.saturating_sub(1);
    }
    Ok(first.py(first.bytes.get(..length).unwrap_or_default()))
});

callback!(common_path, |arguments| {
    let mut names = Vec::new();
    arguments.get(0)?.for_each(|value| {
        names.push(Name::new(value)?);
        Ok(())
    })?;
    check_types(&names)?;
    let Some(first) = names.first() else {
        return Err(value_error("commonpath() arg is an empty sequence"));
    };
    let absolute = |name: &Name| name.bytes.first() == Some(&SEPARATOR);
    if names.iter().any(|name| absolute(name) != absolute(first)) {
        return Err(value_error("Can't mix absolute and relative paths"));
    }
    let split = |name: &Name| -> Vec<Vec<u8>> {
        pieces(&name.bytes)
            .into_iter()
            .filter(|part| *part != b".")
            .map(<[u8]>::to_vec)
            .collect()
    };
    let mut common = split(first);
    for name in &names {
        let count = split(name)
            .iter()
            .zip(&common)
            .take_while(|(a, b)| a == b)
            .count();
        common.truncate(count);
    }
    let mut output = if absolute(first) {
        vec![SEPARATOR]
    } else {
        Vec::new()
    };
    output.extend(common.join(&SEPARATOR));
    Ok(first.py(&output))
});

/// The home directory of `user`, or of the current user.
pub fn home_directory(user: Option<&[u8]>) -> Option<Vec<u8>> {
    use std::os::unix::ffi::OsStringExt;
    if user.is_none()
        && let Some(home) = std::env::var_os("HOME")
    {
        return Some(home.into_vec());
    }
    let entry = match user {
        Some(user) => {
            let user = CString::new(user).ok()?;
            // SAFETY: the name is NUL-terminated. The result points to static
            // storage that is copied before any other lookup.
            unsafe { libc::getpwnam(user.as_ptr()) }
        }
        // SAFETY: both calls only take or return plain values.
        None => unsafe { libc::getpwuid(libc::getuid()) },
    };
    if entry.is_null() {
        return None;
    }
    // SAFETY: a non-null entry holds NUL-terminated strings.
    Some(
        unsafe { std::ffi::CStr::from_ptr((*entry).pw_dir) }
            .to_bytes()
            .to_vec(),
    )
}

fn trim_end(mut path: Vec<u8>) -> Vec<u8> {
    while path.last() == Some(&SEPARATOR) {
        path.pop();
    }
    path
}

callback!(expand_user, |arguments| {
    let name = first(arguments)?;
    let Some(rest) = name.bytes.strip_prefix(b"~") else {
        return Ok(name.py(&name.bytes));
    };
    let end = rest
        .iter()
        .position(|byte| *byte == SEPARATOR)
        .unwrap_or(rest.len());
    let (user, rest) = rest.split_at_checked(end).unwrap_or((rest, &[]));
    let Some(home) = home_directory((!user.is_empty()).then_some(user)) else {
        return Ok(name.py(&name.bytes));
    };
    let mut output = trim_end(if name.is_bytes {
        home
    } else {
        super::filesystem_core::decode_name(&home)
    });
    output.extend_from_slice(rest);
    if output.is_empty() {
        output.push(SEPARATOR);
    }
    Ok(name.py(&output))
});

callback!(expand_variables, |arguments| {
    use std::os::unix::ffi::{OsStrExt, OsStringExt};
    let name = first(arguments)?;
    let mut output = Vec::new();
    let mut rest = name.bytes.as_slice();
    while let Some((byte, after)) = rest.split_first() {
        let word = |bytes: &[u8]| {
            bytes
                .iter()
                .take_while(|byte| byte.is_ascii_alphanumeric() || **byte == b'_')
                .count()
        };
        let reference = if *byte == b'$' {
            after.strip_prefix(b"{").map_or_else(
                || {
                    Some(word(after))
                        .filter(|length| *length > 0)
                        .map(|length| (after.get(..length), length.saturating_add(1)))
                },
                |inner| {
                    inner
                        .iter()
                        .position(|byte| *byte == b'}')
                        .map(|end| (inner.get(..end), end.saturating_add(3)))
                },
            )
        } else {
            None
        };
        if let Some((Some(variable), length)) = reference {
            let encoded = if name.is_bytes {
                variable.to_vec()
            } else {
                encode_name(variable)?
            };
            let value = (!encoded.is_empty() && !encoded.contains(&b'=') && !encoded.contains(&0))
                .then(|| std::env::var_os(std::ffi::OsStr::from_bytes(&encoded)))
                .flatten();
            if let Some(value) = value {
                let value = value.into_vec();
                output.extend(if name.is_bytes {
                    value
                } else {
                    super::filesystem_core::decode_name(&value)
                });
            } else {
                output.extend_from_slice(rest.get(..length).unwrap_or_default());
            }
            rest = rest.get(length..).unwrap_or_default();
        } else {
            output.push(*byte);
            rest = after;
        }
    }
    Ok(name.py(&output))
});

// ---------------------------------------------------------------------------
// Questions about files
// ---------------------------------------------------------------------------

/// Paths of the `stat` family may also be descriptors, which their message for
/// other types mentions.
fn status_path(value: Obj) -> PyResult<Obj> {
    if !value.is_str() && !value.is_bytes() && value.lookup(c"__fspath__")?.is_none() {
        return Err(type_error(&format!(
            "stat: path should be string, bytes, os.PathLike or integer, not {}",
            value.type_name()
        )));
    }
    fspath(value)
}

/// The status of a path or descriptor, or `None` when there is none.
fn find(value: Obj, follow: bool) -> PyResult<Option<libc::stat>> {
    if let Some(descriptor) = value.value().integer() {
        return Ok(c_int::try_from(descriptor).ok().and_then(file_status));
    }
    let shown = status_path(value)?;
    // Names that cannot exist are simply missing.
    let bytes = shown.str_bytes().map_or_else(
        || shown.bytes(),
        |text| {
            let (encoding, errors) = (Encoding::Utf8, Errors::SurrogateEscape);
            codec::encode(&text, encoding, errors, false).ok()
        },
    );
    let Some(path) = bytes.and_then(|bytes| CString::new(bytes).ok()) else {
        return Ok(None);
    };
    Ok(status(&path, follow, libc::AT_FDCWD).ok())
}

fn has_kind(arguments: &Args, follow: bool, kind: libc::mode_t) -> PyResult<Py> {
    Ok(Py::Bool(find(arguments.get(0)?, follow)?.is_some_and(
        |status| status.st_mode & libc::S_IFMT == kind,
    )))
}

callback!(exists, |arguments| Ok(Py::Bool(
    find(arguments.get(0)?, true)?.is_some()
)));
callback!(link_exists, |arguments| Ok(Py::Bool(
    find(arguments.get(0)?, false)?.is_some()
)));
callback!(is_file, |arguments| has_kind(
    arguments,
    true,
    libc::S_IFREG
));
callback!(is_directory, |arguments| has_kind(
    arguments,
    true,
    libc::S_IFDIR
));
callback!(is_link, |arguments| has_kind(
    arguments,
    false,
    libc::S_IFLNK
));
callback!(never, |arguments| {
    fspath(arguments.get(0)?)?;
    Ok(Py::Bool(false))
});

callback!(is_mount, |arguments| {
    let path = path_argument(arguments.get(0)?)?;
    let Ok(own) = status(&path.c_string()?, false, libc::AT_FDCWD) else {
        return Ok(Py::Bool(false));
    };
    if own.st_mode & libc::S_IFMT == libc::S_IFLNK {
        return Ok(Py::Bool(false));
    }
    let mut parent = path.bytes;
    parent.extend_from_slice(b"/..");
    let Some(parent) = CString::new(parent)
        .ok()
        .and_then(|parent| status(&parent, false, libc::AT_FDCWD).ok())
    else {
        return Ok(Py::Bool(false));
    };
    Ok(Py::Bool(
        own.st_dev != parent.st_dev || own.st_ino == parent.st_ino,
    ))
});

/// The status of a path or descriptor that has to exist.
pub fn required(value: Obj, follow: bool) -> PyResult<libc::stat> {
    if value.value().integer().is_some() {
        let descriptor = super::filesystem_core::c_integer(value)?;
        return file_status(descriptor)
            .ok_or_else(|| raise_errno(last_error(), Some(value.to_py()), None));
    }
    let path = path_argument(status_path(value)?)?;
    let name = path.c_string()?;
    settle(&name);
    status(&name, follow, libc::AT_FDCWD).map_err(|errno| path.error(errno))
}

callback!(size, |arguments| Ok(Py::Int(
    required(arguments.get(0)?, true)?.st_size
)));
callback!(modified, |arguments| {
    let status = required(arguments.get(0)?, true)?;
    Ok(Py::Float(super::os::seconds(
        status.st_mtime,
        status.st_mtime_nsec,
    )))
});
callback!(accessed, |arguments| {
    let status = required(arguments.get(0)?, true)?;
    Ok(Py::Float(super::os::seconds(
        status.st_atime,
        status.st_atime_nsec,
    )))
});
callback!(changed, |arguments| {
    let status = required(arguments.get(0)?, true)?;
    Ok(Py::Float(super::os::seconds(
        status.st_ctime,
        status.st_ctime_nsec,
    )))
});

const fn same(first: &libc::stat, second: &libc::stat) -> Py {
    Py::Bool(first.st_ino == second.st_ino && first.st_dev == second.st_dev)
}

callback!(same_file, |arguments| Ok(same(
    &required(arguments.get(0)?, true)?,
    &required(arguments.get(1)?, true)?
)));
callback!(same_open_file, |arguments| {
    for index in 0..2 {
        if arguments.get(index)?.value().integer().is_none() {
            return Err(raise_named(
                c"TypeError",
                &[Py::from("sameopenfile() needs file descriptors")],
            ));
        }
    }
    Ok(same(
        &required(arguments.get(0)?, true)?,
        &required(arguments.get(1)?, true)?,
    ))
});
callback!(same_status, |arguments| {
    let field = |index: usize, name| arguments.get(index)?.attribute(name)?.index();
    Ok(Py::Bool(
        field(0, c"st_ino")? == field(1, c"st_ino")?
            && field(0, c"st_dev")? == field(1, c"st_dev")?,
    ))
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_like_cpython() {
        for (path, expected) in [
            ("", "."),
            ("a//b/./c/..", "a/b"),
            ("../../a", "../../a"),
            ("/../a", "/a"),
            ("//a/b", "//a/b"),
            ("///a", "/a"),
            ("a/..", "."),
            ("a/../..", ".."),
            ("/", "/"),
        ] {
            assert_eq!(normalize(path.as_bytes()), expected.as_bytes(), "{path:?}");
        }
    }

    #[test]
    fn splits_heads_and_extensions_like_cpython() {
        for (path, head, tail) in [
            ("a/b", "a", "b"),
            ("a/b/", "a/b", ""),
            ("/a", "/", "a"),
            ("//a", "//", "a"),
            ("a//b", "a", "b"),
            ("a", "", "a"),
        ] {
            assert_eq!(parts(path.as_bytes()), (head.as_bytes(), tail.as_bytes()));
        }
        for (path, length) in [
            ("a.tar.gz", 5),
            (".bashrc", 7),
            ("..a.b", 3),
            ("a.b/c", 5),
            ("a.", 1),
        ] {
            assert_eq!(extension_start(path.as_bytes()), length, "{path:?}");
        }
    }
}
