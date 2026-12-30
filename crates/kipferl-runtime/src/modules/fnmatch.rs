//! `fnmatch`: shell-style name patterns.
use super::codec::code_points;
use super::filesystem_core::fspath;
use super::fnmatch_core::Pattern;
use super::py_api::{
    Args, Kept, Obj, Py, PyResult, callback, module, run_python_asset, type_error,
};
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
        run_python_asset!(module, c"fnmatch.py", "python/fnmatch.py");
    }
}

/// Code points of a `str`, or the numbers in `bytes`; the flag tells `bytes`.
fn points(value: Obj) -> Option<(Vec<u32>, bool)> {
    value.str_bytes().map_or_else(
        || {
            let bytes = value.bytes()?;
            Some((bytes.into_iter().map(u32::from).collect(), true))
        },
        |text| Some((code_points(&text).collect(), false)),
    )
}

/// A pattern that knows which type of name it accepts.
struct Matcher {
    pattern: Pattern,
    is_bytes: bool,
}

impl Matcher {
    fn new(pattern: Obj) -> PyResult<Self> {
        let (points, is_bytes) = points(pattern).ok_or_else(|| {
            type_error(&format!(
                "object of type '{}' has no len()",
                pattern.type_name()
            ))
        })?;
        Ok(Self {
            pattern: Pattern::new(&points),
            is_bytes,
        })
    }

    fn matches(&self, name: Obj) -> PyResult<bool> {
        let (points, is_bytes) = points(name).ok_or_else(|| {
            type_error(&format!(
                "expected string or bytes-like object, got '{}'",
                name.type_name()
            ))
        })?;
        if self.is_bytes != is_bytes {
            return Err(type_error(if is_bytes {
                "cannot use a string pattern on a bytes-like object"
            } else {
                "cannot use a bytes pattern on a string-like object"
            }));
        }
        Ok(self.pattern.matches(&points))
    }
}

fn is_match(name: Obj, pattern: Obj) -> PyResult<Py> {
    Ok(Py::Bool(Matcher::new(pattern)?.matches(name)?))
}

callback!(match_path, |arguments| {
    // The second `__fspath__` may collect what the first one returned.
    let name = Kept::new(fspath(arguments.get(0)?)?);
    let pattern = fspath(arguments.get(1)?)?;
    is_match(name.get(), pattern)
});
callback!(match_name, |arguments| is_match(
    arguments.get(0)?,
    arguments.get(1)?
));

callback!(filter, |arguments| {
    let matcher = Matcher::new(fspath(arguments.get(1)?)?)?;
    let mut kept = Vec::new();
    arguments.get(0)?.for_each(|name| {
        if matcher.matches(name)? {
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
        .map(|part| {
            let (part, _) = points(part).ok_or_else(|| type_error("path parts must be str"))?;
            Ok(folded(part, ignore_case))
        })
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
