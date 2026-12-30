//! `pwd` and `grp`: the users and groups of the system.

use std::ffi::{CStr, CString, c_char};

use super::py_api::{self, Obj, Py, PyResult, bind, callback, value_error};
use crate::native::{NativeModule, NativeModuleKind, Value};

pub(super) const PWD: NativeModule = module(c"pwd", |_: Value| {
    if let Some(module) = py_api::module(c"pwd") {
        bind(module, c"_find(key)", user);
        bind(module, c"_all()", users);
        py_api::run_python_asset!(module, c"pwd", "python/pwd.py");
    }
});

pub(super) const GRP: NativeModule = module(c"grp", |_: Value| {
    if let Some(module) = py_api::module(c"grp") {
        bind(module, c"_find(key)", group);
        bind(module, c"_all()", groups);
        py_api::run_python_asset!(module, c"grp", "python/grp.py");
    }
});

const fn module(name: &'static CStr, initializer: fn(Value)) -> NativeModule {
    NativeModule {
        name,
        kind: NativeModuleKind::Create,
        functions: &[],
        signatures: &[],
        int_constants: &[],
        type_aliases: &[],
        initializer: Some(initializer),
    }
}

/// A number or a name.
enum Key {
    Id(u32),
    Name(CString),
}

/// None for a number that no account can have.
fn key(argument: Obj) -> PyResult<Option<Key>> {
    if let Some(name) = argument.str_bytes() {
        return CString::new(name)
            .map(|name| Some(Key::Name(name)))
            .map_err(|_| value_error("embedded null byte"));
    }
    Ok(u32::try_from(argument.index()?).ok().map(Key::Id))
}

fn text(pointer: *const c_char) -> Py {
    if pointer.is_null() {
        return Py::Str(Vec::new());
    }
    // SAFETY: the C library returned a text that ends with NUL; it stays valid
    // until the next call for an account, and the copy is made at once.
    let bytes = unsafe { CStr::from_ptr(pointer) }.to_bytes();
    Py::Str(super::filesystem_core::decode_name(bytes))
}

fn user_row(entry: *const libc::passwd) -> Option<Py> {
    // SAFETY: the C library returned null or an entry that stays valid until
    // the next call; the VM runs on one thread.
    let entry = unsafe { entry.as_ref() }?;
    Some(Py::Tuple(vec![
        text(entry.pw_name),
        text(entry.pw_passwd),
        Py::Int(i64::from(entry.pw_uid)),
        Py::Int(i64::from(entry.pw_gid)),
        text(entry.pw_gecos),
        text(entry.pw_dir),
        text(entry.pw_shell),
    ]))
}

fn group_row(entry: *const libc::group) -> Option<Py> {
    // SAFETY: as in `user_row`.
    let entry = unsafe { entry.as_ref() }?;
    let mut members = Vec::new();
    let mut member = entry.gr_mem;
    // SAFETY: `gr_mem` is null or an array of texts that ends with null.
    while let Some(name) = unsafe { member.as_ref() }.filter(|name| !name.is_null()) {
        members.push(text(*name));
        // SAFETY: the entry was not the last one.
        member = unsafe { member.add(1) };
    }
    Some(Py::Tuple(vec![
        text(entry.gr_name),
        text(entry.gr_passwd),
        Py::Int(i64::from(entry.gr_gid)),
        Py::List(members),
    ]))
}

callback!(user, |arguments| {
    let row = match key(arguments.get(0)?)? {
        // SAFETY: the call takes a number.
        Some(Key::Id(id)) => user_row(unsafe { libc::getpwuid(id) }),
        // SAFETY: `name` ends with NUL.
        Some(Key::Name(name)) => user_row(unsafe { libc::getpwnam(name.as_ptr()) }),
        None => None,
    };
    Ok(row.unwrap_or(Py::None))
});

callback!(group, |arguments| {
    let row = match key(arguments.get(0)?)? {
        // SAFETY: the call takes a number.
        Some(Key::Id(id)) => group_row(unsafe { libc::getgrgid(id) }),
        // SAFETY: `name` ends with NUL.
        Some(Key::Name(name)) => group_row(unsafe { libc::getgrnam(name.as_ptr()) }),
        None => None,
    };
    Ok(row.unwrap_or(Py::None))
});

callback!(users, |_arguments| {
    // SAFETY: the calls take no arguments and the VM runs on one thread.
    unsafe { libc::setpwent() };
    // SAFETY: as above; the row is copied before the next call.
    let rows = std::iter::from_fn(|| user_row(unsafe { libc::getpwent() })).collect();
    // SAFETY: as above.
    unsafe { libc::endpwent() };
    Ok(Py::List(rows))
});

callback!(groups, |_arguments| {
    // SAFETY: the calls take no arguments and the VM runs on one thread.
    unsafe { libc::setgrent() };
    // SAFETY: as above; the row is copied before the next call.
    let rows = std::iter::from_fn(|| group_row(unsafe { libc::getgrent() })).collect();
    // SAFETY: as above.
    unsafe { libc::endgrent() };
    Ok(Py::List(rows))
});
