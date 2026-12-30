//! `pickle` in the data format of `CPython`. The Python layer checks arguments
//! and has the classes; `pickle_write` and `pickle_read` do the work.

use std::cell::{Cell, RefCell};

use kipferl_pocketpy_sys as ffi;

use super::pickle_read::{Options, Reader, Source, find_global};
use super::pickle_write::{self, Memo};
use super::py_api::{
    Obj, Py, bind, callback, drop_state, module, new_object, new_type, object_type,
    run_python_asset, type_error,
};
use crate::native::{NativeModule, NativeModuleKind, Value};

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"pickle",
    kind: NativeModuleKind::Extend,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

thread_local! {
    /// The protocol of the data that is being read, for `find_class()`.
    static PROTOCOL: Cell<u8> = const { Cell::new(0) };
    /// The class of the memo of a `Pickler`.
    static MEMO: Cell<Option<ffi::py_Type>> = const { Cell::new(None) };
}

/// Tell `find_class()` which protocol the data has.
pub(super) fn set_protocol(protocol: u8) -> u8 {
    PROTOCOL.replace(protocol)
}

fn initialize(_: Value) {
    let Some(module) = module(c"pickle") else {
        return;
    };
    let memo = new_type(
        module,
        c"_Memo",
        object_type(),
        Some(drop_state::<RefCell<Memo>>),
    );
    MEMO.set(Some(memo));
    bind(module, c"_new_positions()", new_positions);
    bind(
        module,
        c"_write(obj, protocol, fix_imports, pickler, memo, kept)",
        write,
    );
    bind(
        module,
        c"_read(data, source, fix_imports, encoding, errors, buffers, unpickler, memo)",
        read,
    );
    bind(
        module,
        c"_find_class(module, name, fix_imports)",
        find_class,
    );
    run_python_asset!(module, c"pickle", "python/pickle.py");
}

callback!(new_positions, |_| {
    let class = MEMO
        .get()
        .ok_or_else(|| type_error("pickle is not loaded"))?;
    Ok(new_object(class, RefCell::new(Memo::default())).to_py())
});

callback!(write, |arguments| {
    let memo = arguments.get(4)?;
    if MEMO.get() != Some(memo.type_id()) {
        return Err(type_error("expected the memo of a Pickler"));
    }
    // SAFETY: only `new_positions` makes objects of this class.
    let memo = unsafe { memo.state::<RefCell<Memo>>() };
    let mut memo = memo
        .try_borrow_mut()
        .map_err(|_| pickle_write::not_ready("this Pickler is writing another object"))?;
    pickle_write::write(
        arguments.get(0)?,
        arguments.get(1)?.index()?,
        arguments.get(2)?.truthy()?,
        arguments.some(3),
        &mut memo,
        arguments.get(5)?,
    )
    .map(Py::Bytes)
});

callback!(read, |arguments| {
    let (source, data) = match arguments.some(1).and_then(|source| source.sequence()) {
        None => (Source::Data, arguments.get(0)?.bytes_like()?),
        Some(methods) => {
            let [read, readline, peek] = methods.as_slice() else {
                return Err(type_error("expected the methods of a file"));
            };
            let peek = Some(*peek).filter(|peek| !peek.is_none());
            (Source::File(*read, *readline, peek), Vec::new())
        }
    };
    let options = Options {
        fix_imports: arguments.get(2)?.truthy()?,
        encoding: arguments.get(3)?,
        errors: arguments.get(4)?,
    };
    let before = set_protocol(0);
    let result = Reader::read(
        source,
        data,
        options,
        arguments.some(5),
        arguments.some(6),
        arguments.get(7)?,
    );
    set_protocol(before);
    result.map(Obj::to_py)
});

callback!(find_class, |arguments| {
    let text = |index: usize| {
        arguments.get(index)?.string().ok_or_else(|| {
            type_error("find_class() needs the names of a module and of a class as str")
        })
    };
    let (module, name) = (text(0)?, text(1)?);
    find_global(&module, &name, PROTOCOL.get(), arguments.get(2)?.truthy()?).map(Obj::to_py)
});
