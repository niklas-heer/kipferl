//! `shutil`, adapted from `CPython`'s Python source over native copying.
use std::ffi::c_int;
use std::fs::File;
use std::io::{self, Read};
use std::mem::ManuallyDrop;
use std::os::fd::FromRawFd;

use super::filesystem_core::{c_integer, path_argument};
use super::os_error::raise_io;
use super::py_api::{Py, bind, callback, module, run_source};
use super::signal;
use crate::native::{NativeModule, NativeModuleKind, Value};

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"shutil",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

/// How much is copied before a signal handler gets its turn.
const STEP: u64 = 64 << 20;

fn initialize(_: Value) {
    if let Some(module) = module(c"shutil") {
        bind(module, c"_copy_data(source, target)", copy_data);
        bind(
            module,
            c"_copy_attributes(source, target, follow)",
            copy_attributes,
        );
        bind(module, c"_remove_tree(path)", remove_tree);
        run_source(module, c"shutil.py", include_str!("python/shutil.py"));
    }
}

/// A file that leaves its descriptor open.
fn borrow(descriptor: c_int) -> ManuallyDrop<File> {
    // SAFETY: the Python file object owns the descriptor and stays open during
    // the call, and `ManuallyDrop` never closes it.
    ManuallyDrop::new(unsafe { File::from_raw_fd(descriptor) })
}

callback!(copy_data, |arguments| {
    let source = borrow(c_integer(arguments.get(0)?)?);
    let target = borrow(c_integer(arguments.get(1)?)?);
    // The standard library shares or copies the data inside the kernel where
    // the system offers that.
    while io::copy(&mut (&*source).take(STEP), &mut &*target)
        .map_err(|error| raise_io(&error, None))?
        > 0
    {
        signal::run_pending()?;
    }
    Ok(Py::None)
});

callback!(remove_tree, |arguments| {
    let path = path_argument(arguments.get(0)?)?;
    Ok(Py::Bool(std::fs::remove_dir_all(path.path()).is_ok()))
});

#[cfg(not(target_os = "linux"))]
callback!(copy_attributes, |_| Ok(Py::None));

// The extended attributes of a file; those that the target cannot take are
// left out, as in `CPython`.
#[cfg(target_os = "linux")]
callback!(copy_attributes, |arguments| {
    let source = path_argument(arguments.get(0)?)?.c_string()?;
    let target = path_argument(arguments.get(1)?)?.c_string()?;
    let follow = arguments.get(2)?.truthy()?;
    match attributes::copy(&source, &target, follow) {
        Err(errno) => Err(super::os_error::raise_errno(errno, None, None)),
        Ok(()) => Ok(Py::None),
    }
});

#[cfg(target_os = "linux")]
mod attributes {
    use std::ffi::{CStr, c_int};

    use crate::modules::stream::last_error;

    /// Call `read` with a growing buffer until the value fits.
    fn grow(mut read: impl FnMut(*mut u8, usize) -> isize) -> Result<Vec<u8>, c_int> {
        let mut size = 256_usize;
        loop {
            let mut buffer = vec![0_u8; size];
            match usize::try_from(read(buffer.as_mut_ptr(), size)) {
                Ok(length) => {
                    buffer.truncate(length);
                    return Ok(buffer);
                }
                Err(_) if last_error() == libc::ERANGE && size < 1 << 20 => {
                    size = size.saturating_mul(4);
                }
                Err(_) => return Err(last_error()),
            }
        }
    }

    pub fn copy(source: &CStr, target: &CStr, follow: bool) -> Result<(), c_int> {
        let names = grow(|buffer, size| {
            // SAFETY: the path is NUL-terminated and `buffer` holds `size` bytes.
            unsafe {
                if follow {
                    libc::listxattr(source.as_ptr(), buffer.cast(), size)
                } else {
                    libc::llistxattr(source.as_ptr(), buffer.cast(), size)
                }
            }
        });
        let names = match names {
            Ok(names) => names,
            Err(libc::ENOTSUP | libc::ENODATA | libc::EINVAL) => return Ok(()),
            Err(errno) => return Err(errno),
        };
        for name in names.split_inclusive(|byte| *byte == 0) {
            let Ok(name) = CStr::from_bytes_with_nul(name) else {
                continue;
            };
            let copied = grow(|buffer, size| {
                // SAFETY: as above.
                unsafe {
                    if follow {
                        libc::getxattr(source.as_ptr(), name.as_ptr(), buffer.cast(), size)
                    } else {
                        libc::lgetxattr(source.as_ptr(), name.as_ptr(), buffer.cast(), size)
                    }
                }
            })
            .and_then(|value| {
                let data = value.as_ptr().cast();
                // SAFETY: `data` points to `value`, which outlives the call.
                let result = unsafe {
                    if follow {
                        libc::setxattr(target.as_ptr(), name.as_ptr(), data, value.len(), 0)
                    } else {
                        libc::lsetxattr(target.as_ptr(), name.as_ptr(), data, value.len(), 0)
                    }
                };
                if result == 0 {
                    Ok(())
                } else {
                    Err(last_error())
                }
            });
            match copied {
                Ok(())
                | Err(libc::EPERM | libc::ENOTSUP | libc::ENODATA | libc::EINVAL | libc::EACCES) => {
                }
                Err(errno) => return Err(errno),
            }
        }
        Ok(())
    }
}
