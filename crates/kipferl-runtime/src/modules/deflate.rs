//! The private module `_deflate`: streams of raw deflate data for `gzip` and
//! `zipfile`. The buffered reader for both is in `python/deflate.py`.

use std::cell::{Cell, RefCell};

use flate2::{Compress, Compression, Decompress, FlushCompress, FlushDecompress, Status};
use kipferl_pocketpy_sys as ffi;

use super::py_api::{self, Obj, Py, PyResult, Raised, bind, callback, property};
use crate::native::{NativeModule, NativeModuleKind, Value};

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"_deflate",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

const CHUNK: usize = 64 * 1024;

thread_local! {
    static TYPES: Cell<Types> = const { Cell::new(Types { compressor: 0, decompressor: 0 }) };
}

#[derive(Clone, Copy)]
struct Types {
    compressor: ffi::py_Type,
    decompressor: ffi::py_Type,
}

type Compressor = RefCell<Compress>;

struct Decompressor {
    stream: Decompress,
    /// Input that waits for the next call.
    waiting: Vec<u8>,
    /// The bytes after the end of the stream.
    unused: Vec<u8>,
    ended: bool,
}

fn initialize(_module: Value) {
    let Some(module) = py_api::module(c"_deflate") else {
        return;
    };
    let object = py_api::object_type();
    let types = Types {
        compressor: py_api::new_type(
            module,
            c"Compressor",
            object,
            Some(py_api::drop_state::<Compressor>),
        ),
        decompressor: py_api::new_type(
            module,
            c"Decompressor",
            object,
            Some(py_api::drop_state::<RefCell<Decompressor>>),
        ),
    };
    TYPES.set(types);
    let compressor = py_api::type_object(types.compressor);
    bind(compressor, c"compress(self, data)", compress);
    bind(compressor, c"flush(self, finish=True)", flush);
    let decompressor = py_api::type_object(types.decompressor);
    bind(
        decompressor,
        c"decompress(self, data, max_length)",
        decompress,
    );
    property(types.decompressor, c"eof", eof);
    property(types.decompressor, c"unused_data", unused_data);
    bind(module, c"compressor(level)", new_compressor);
    bind(module, c"decompressor()", new_decompressor);
    py_api::run_source(module, c"_deflate", include_str!("python/deflate.py"));
}

fn error(message: &str) -> Raised {
    let class = py_api::module(c"_deflate").and_then(|module| module.dict_attribute(c"error"));
    match class.map(|class| class.call(&[Py::from(message)])) {
        Some(Ok(exception)) => py_api::raise_object(exception),
        Some(Err(raised)) => raised,
        None => py_api::value_error(message),
    }
}

fn compressor_of(object: &Obj) -> PyResult<&Compressor> {
    if !object.is_instance(TYPES.get().compressor) {
        return Err(py_api::type_error("expected a compressor"));
    }
    // SAFETY: the check establishes the type, and only `new_compressor`
    // creates its objects.
    Ok(unsafe { object.state::<Compressor>() })
}

fn decompressor_of(object: &Obj) -> PyResult<&RefCell<Decompressor>> {
    if !object.is_instance(TYPES.get().decompressor) {
        return Err(py_api::type_error("expected a decompressor"));
    }
    // SAFETY: the check establishes the type, and only `new_decompressor`
    // creates its objects.
    Ok(unsafe { object.state::<RefCell<Decompressor>>() })
}

callback!(new_compressor, |arguments| {
    let level = match arguments.get(0)?.index()? {
        -1 => Compression::default(),
        level => u32::try_from(level)
            .ok()
            .filter(|level| *level <= 9)
            .map(Compression::new)
            .ok_or_else(|| py_api::value_error("Invalid initialization option"))?,
    };
    Ok(Py::Obj(py_api::new_object(
        TYPES.get().compressor,
        RefCell::new(Compress::new(level, false)),
    )))
});

callback!(new_decompressor, |_arguments| Ok(Py::Obj(
    py_api::new_object(
        TYPES.get().decompressor,
        RefCell::new(Decompressor {
            stream: Decompress::new(false),
            waiting: Vec::new(),
            unused: Vec::new(),
            ended: false,
        }),
    )
)));

/// How far a counter of the stream moved, which one call keeps small.
fn moved(before: u64, after: u64) -> usize {
    usize::try_from(after.saturating_sub(before)).unwrap_or(usize::MAX)
}

fn run_compressor(stream: &mut Compress, data: &[u8], mode: FlushCompress) -> PyResult<Py> {
    let mut output = Vec::new();
    let mut buffer = vec![0; CHUNK];
    let mut rest = data;
    loop {
        let (read, written) = (stream.total_in(), stream.total_out());
        let status = stream
            .compress(rest, &mut buffer, mode)
            .map_err(|_| error("Error -2 while compressing data"))?;
        let written = moved(written, stream.total_out());
        rest = rest
            .get(moved(read, stream.total_in())..)
            .unwrap_or_default();
        output.extend_from_slice(buffer.get(..written).unwrap_or_default());
        // A buffer with free space means that nothing else waits.
        if status == Status::StreamEnd || rest.is_empty() && written < buffer.len() {
            return Ok(Py::Bytes(output));
        }
    }
}

callback!(compress, |arguments| {
    let object = arguments.get(0)?;
    let data = arguments.get(1)?.bytes_like()?;
    let mut stream = compressor_of(&object)?.borrow_mut();
    run_compressor(&mut stream, &data, FlushCompress::None)
});

callback!(flush, |arguments| {
    let object = arguments.get(0)?;
    let mode = if arguments.get(1)?.truthy()? {
        FlushCompress::Finish
    } else {
        FlushCompress::Sync
    };
    let mut stream = compressor_of(&object)?.borrow_mut();
    run_compressor(&mut stream, &[], mode)
});

// Decompress at most `max_length` bytes and keep the input that is left.
callback!(decompress, |arguments| {
    let object = arguments.get(0)?;
    let data = arguments.get(1)?.bytes_like()?;
    let limit = usize::try_from(arguments.get(2)?.index()?).unwrap_or(usize::MAX);
    let mut state = decompressor_of(&object)?.borrow_mut();
    let state = &mut *state;
    let mut input = std::mem::take(&mut state.waiting);
    input.extend_from_slice(&data);
    let mut rest = input.as_slice();
    let mut output = Vec::new();
    let mut buffer = vec![0; CHUNK.min(limit)];
    while !state.ended && output.len() < limit {
        let room = buffer.len().min(limit.saturating_sub(output.len()));
        let (read, written) = (state.stream.total_in(), state.stream.total_out());
        let status = state
            .stream
            .decompress(
                rest,
                buffer.get_mut(..room).unwrap_or_default(),
                FlushDecompress::None,
            )
            .map_err(|_| error("Error -3 while decompressing data: invalid deflate data"))?;
        let read = moved(read, state.stream.total_in());
        let written = moved(written, state.stream.total_out());
        rest = rest.get(read..).unwrap_or_default();
        output.extend_from_slice(buffer.get(..written).unwrap_or_default());
        if status == Status::StreamEnd {
            state.ended = true;
        } else if read == 0 && written == 0 {
            break;
        }
    }
    if state.ended {
        state.unused.extend_from_slice(rest);
    } else {
        state.waiting = rest.to_vec();
    }
    Ok(Py::Bytes(output))
});

callback!(eof, |arguments| Ok(Py::Bool(
    decompressor_of(&arguments.get(0)?)?.borrow().ended
)));
callback!(unused_data, |arguments| Ok(Py::Bytes(
    decompressor_of(&arguments.get(0)?)?.borrow().unused.clone()
)));
