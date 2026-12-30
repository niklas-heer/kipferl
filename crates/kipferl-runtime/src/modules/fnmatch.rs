//! `fnmatch`: shell-style name patterns.
use super::codec::code_points;
use super::filesystem_core::fspath;
use super::fnmatch_core::Pattern;
use super::py_api::{Args, Obj, Py, PyResult, callback, module, run_source, type_error};
use crate::native::{NativeModule, NativeModuleKind, NativeSignature, Value};

const SIGNATURES: &[NativeSignature] = &[
    NativeSignature {
        signature: c"fnmatch(name, pat)",
        callback: match_path,
    },
    NativeSignature {
        signature: c"fnmatchcase(name, pat)",
        callback: match_name,
    },
    NativeSignature {
        signature: c"filter(names, pat)",
        callback: filter,
    },
    NativeSignature {
        signature: c"_match_parts(parts, patterns, ignore_case)",
        callback: match_parts,
    },
];

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"fnmatch",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: SIGNATURES,
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

fn initialize(_: Value) {
    if let Some(module) = module(c"fnmatch") {
        run_source(module, c"fnmatch.py", include_str!("python/fnmatch.py"));
    }
}

/// Code points of a `str`, or the numbers in `bytes`.
fn points(value: Obj) -> PyResult<(Vec<u32>, bool)> {
    if let Some(text) = value.str_bytes() {
        return Ok((code_points(&text).collect(), false));
    }
    if let Some(bytes) = value.bytes() {
        return Ok((bytes.into_iter().map(u32::from).collect(), true));
    }
    Err(type_error(&format!(
        "expected str, bytes or os.PathLike object, not {}",
        value.type_name()
    )))
}

fn is_match(name: Obj, pattern: Obj) -> PyResult<Py> {
    let (pattern, pattern_is_bytes) = points(pattern)?;
    let (name, name_is_bytes) = points(name)?;
    if pattern_is_bytes != name_is_bytes {
        return Err(type_error(if name_is_bytes {
            "cannot use a string pattern on a bytes-like object"
        } else {
            "cannot use a bytes pattern on a string-like object"
        }));
    }
    Ok(Py::Bool(Pattern::new(&pattern).matches(&name)))
}

callback!(match_path, |arguments| is_match(
    fspath(arguments.get(0)?)?,
    fspath(arguments.get(1)?)?
));
callback!(match_name, |arguments| is_match(
    arguments.get(0)?,
    arguments.get(1)?
));

callback!(filter, |arguments| {
    let (pattern, _) = points(fspath(arguments.get(1)?)?)?;
    let pattern = Pattern::new(&pattern);
    let mut kept = Vec::new();
    arguments.get(0)?.for_each(|name| {
        if pattern.matches(&points(fspath(name)?)?.0) {
            kept.push(name.to_py());
        }
        Ok(())
    })?;
    Ok(Py::List(kept))
});

fn folded(points: Vec<u32>, ignore_case: bool) -> Vec<u32> {
    if !ignore_case {
        return points;
    }
    points
        .into_iter()
        .flat_map(|value| {
            char::from_u32(value).map_or_else(
                || vec![value],
                |character| character.to_lowercase().map(u32::from).collect(),
            )
        })
        .collect()
}

fn part_list(arguments: &Args, index: usize, ignore_case: bool) -> PyResult<Vec<Vec<u32>>> {
    arguments
        .get(index)?
        .sequence()
        .unwrap_or_default()
        .into_iter()
        .map(|part| points(part).map(|(part, _)| folded(part, ignore_case)))
        .collect()
}

// Match path components from the right, as `PurePath.match` does.
callback!(match_parts, |arguments| {
    let ignore_case = arguments.get(2)?.truthy()?;
    let parts = part_list(arguments, 0, ignore_case)?;
    let patterns = part_list(arguments, 1, ignore_case)?;
    let matched = patterns.len() <= parts.len()
        && patterns
            .iter()
            .rev()
            .zip(parts.iter().rev())
            .all(|(pattern, part)| Pattern::new(pattern).matches(part));
    Ok(Py::Bool(matched))
});
