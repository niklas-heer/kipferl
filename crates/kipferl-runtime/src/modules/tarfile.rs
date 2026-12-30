use std::ffi::c_int;
use std::fs::File;
use std::io::Read;

use kipferl_pocketpy_sys as ffi;

use crate::native::{
    Arguments, NativeFunction, NativeModule, NativeModuleKind, RootFrame, Value, execute_module,
    return_bytes, return_value, runtime_error, type_error, value_error,
};

const MAX_ARCHIVE_SIZE: u32 = 64 * 1024 * 1024;

const COMPATIBILITY_SOURCE: &str = r#"
import io
import posixpath


ReadError = ValueError


def is_tarfile(name):
    try:
        _names(name)
        return True
    except Exception:
        return False


class TarFile:
    def __init__(self, name, mode="r"):
        if mode != "r":
            raise ValueError("only read mode is supported")
        self._name = name
        self._entries = _names(name)
        self.closed = False

    def getnames(self):
        return [name for name, _, _ in self._entries]

    def _find(self, name, end=None):
        # The last member of a name replaces the earlier ones.
        index = len(self._entries) if end is None else end
        while index > 0:
            index -= 1
            if self._entries[index][0] == name:
                return index
        return None

    def extractfile(self, member):
        index = self._find(member.rstrip("/"))
        if index is None:
            raise KeyError(f"filename {member!r} not found")
        for _ in range(len(self._entries)):
            name, kind, target = self._entries[index]
            if kind == "file":
                return io.BytesIO(_read_member(self._name, index))
            if kind == "symlink":
                target = posixpath.normpath(posixpath.join(posixpath.dirname(name), target))
                index = self._find(target)
            elif kind == "link":
                index = self._find(posixpath.normpath(target), index)
            else:
                return None
            if index is None:
                raise KeyError(f"linkname {target!r} not found")
        raise KeyError(f"linkname {member!r} not found")

    def close(self):
        self.closed = True

    def __enter__(self):
        return self

    def __exit__(self, *args):
        self.close()


def open(name, mode="r"):
    return TarFile(name, mode)
"#;

const FUNCTIONS: &[NativeFunction] = &[
    NativeFunction {
        name: c"_names",
        callback: names,
    },
    NativeFunction {
        name: c"_read_member",
        callback: read_member,
    },
];

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"tarfile",
    kind: NativeModuleKind::Create,
    functions: FUNCTIONS,
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

#[expect(
    clippy::panic,
    reason = "Initialization runs before user code; failure to compile the checked-in compatibility source is a fatal runtime build defect."
)]
fn initialize(module: Value) {
    if !execute_module(module, COMPATIBILITY_SOURCE) {
        // SAFETY: initialization failed with a live PocketPy exception.
        unsafe { kipferl_pocketpy_sys::py_printexc() };
        panic!("embedded tarfile compatibility layer failed");
    }
}

fn open_archive(path: &str) -> Result<tar::Archive<File>, ()> {
    let file = File::open(path).map_err(|_| ())?;
    let length = file.metadata().map_err(|_| ())?.len();
    if !(1024..=u64::from(MAX_ARCHIVE_SIZE)).contains(&length) {
        return Err(());
    }
    Ok(tar::Archive::new(file))
}

unsafe extern "C" fn names(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    if !arguments.require_arity(1, 1) {
        return false;
    }
    let Some(path) = arguments.get(0).and_then(Value::string) else {
        return type_error(c"filename must be a string");
    };
    let Ok(mut archive) = open_archive(&path) else {
        return value_error(c"not a tar archive");
    };
    let Ok(entries) = archive.entries() else {
        return value_error(c"not a tar archive");
    };
    let mut members = Vec::new();
    for entry in entries {
        let Ok(entry) = entry else {
            return value_error(c"not a tar archive");
        };
        let kind = entry.header().entry_type();
        if kind.is_pax_global_extensions() {
            continue;
        }
        let Ok(path) = entry.path() else {
            return value_error(c"invalid tar member name");
        };
        let Some(path) = path.to_str() else {
            return value_error(c"invalid tar member name");
        };
        let target = if kind.is_symlink() || kind.is_hard_link() {
            let Ok(Some(target)) = entry.link_name() else {
                return value_error(c"invalid tar link name");
            };
            let Some(target) = target.to_str() else {
                return value_error(c"invalid tar link name");
            };
            target.to_owned()
        } else {
            String::new()
        };
        let kind = if kind.is_symlink() {
            "symlink"
        } else if kind.is_hard_link() {
            "link"
        } else if kind.is_dir()
            || kind.is_fifo()
            || kind.is_character_special()
            || kind.is_block_special()
        {
            "special"
        } else {
            "file"
        };
        members.push([
            path.trim_end_matches('/').to_owned(),
            kind.to_owned(),
            target,
        ]);
    }
    let mut roots = RootFrame::new();
    let output = roots.list();
    for member in members {
        let mut roots = RootFrame::new();
        let Some(tuple) = roots.tuple(member.len()) else {
            return value_error(c"tar member is too large");
        };
        for (index, text) in member.iter().enumerate() {
            let Some(text) = roots.string(text) else {
                return value_error(c"tar member name is too large");
            };
            tuple.tuple_set(index, text);
        }
        output.list_append(tuple);
    }
    return_value(output)
}

unsafe extern "C" fn read_member(argc: c_int, stack: ffi::py_StackRef) -> bool {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    if !arguments.require_arity(2, 2) {
        return false;
    }
    let Some(path) = arguments.get(0).and_then(Value::string) else {
        return type_error(c"filename must be a string");
    };
    let Some(position) = arguments
        .get(1)
        .and_then(Value::integer)
        .and_then(|position| usize::try_from(position).ok())
    else {
        return type_error(c"member position must be an integer");
    };
    let Ok(mut archive) = open_archive(&path) else {
        return value_error(c"not a tar archive");
    };
    let Ok(entries) = archive.entries() else {
        return value_error(c"not a tar archive");
    };
    let mut index = 0_usize;
    for entry in entries {
        let Ok(entry) = entry else {
            return value_error(c"not a tar archive");
        };
        if entry.header().entry_type().is_pax_global_extensions() {
            continue;
        }
        if index != position {
            index = index.saturating_add(1);
            continue;
        }
        let size = entry.size();
        if size > u64::from(MAX_ARCHIVE_SIZE) {
            return value_error(c"tar member is too large");
        }
        let mut bytes = Vec::new();
        if entry
            .take(u64::from(MAX_ARCHIVE_SIZE.saturating_add(1)))
            .read_to_end(&mut bytes)
            .is_err()
        {
            return runtime_error(c"unable to read tar member");
        }
        if bytes.len() > usize::try_from(MAX_ARCHIVE_SIZE).unwrap_or(usize::MAX) {
            return value_error(c"tar member is too large");
        }
        if u64::try_from(bytes.len()) != Ok(size) {
            return value_error(c"unexpected end of data");
        }
        return return_bytes(&bytes);
    }
    runtime_error(c"unable to read tar member")
}

#[cfg(test)]
mod tests {
    use super::open_archive;

    #[test]
    fn rejects_short_non_archives_before_parsing() {
        let path = std::env::temp_dir().join(format!(
            "kipferl-invalid-tar-{}-{}",
            std::process::id(),
            std::thread::current().name().unwrap_or("test")
        ));
        std::fs::write(&path, [0_u8; 512]).expect("write invalid archive");
        assert!(open_archive(path.to_str().expect("UTF-8 temp path")).is_err());
        std::fs::remove_file(path).expect("remove invalid archive");
    }
}
