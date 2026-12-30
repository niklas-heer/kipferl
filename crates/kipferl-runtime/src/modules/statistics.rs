use std::ffi::c_int;

use kipferl_pocketpy_sys as ffi;

use super::statistics_core::{self, Number};
use crate::native::{
    Arguments, NativeFunction, NativeModule, NativeModuleKind, RootFrame, Value, return_number,
    return_value, type_error, value_error,
};

const FUNCTIONS: &[NativeFunction] = &[
    NativeFunction {
        name: c"mean",
        callback: mean,
    },
    NativeFunction {
        name: c"median",
        callback: median,
    },
    NativeFunction {
        name: c"median_low",
        callback: median_low,
    },
    NativeFunction {
        name: c"median_high",
        callback: median_high,
    },
    NativeFunction {
        name: c"mode",
        callback: mode,
    },
    NativeFunction {
        name: c"variance",
        callback: variance,
    },
    NativeFunction {
        name: c"pvariance",
        callback: pvariance,
    },
    NativeFunction {
        name: c"stdev",
        callback: stdev,
    },
    NativeFunction {
        name: c"pstdev",
        callback: pstdev,
    },
];

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"statistics",
    kind: NativeModuleKind::Create,
    functions: FUNCTIONS,
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: None,
};

#[derive(Clone, Copy)]
enum Sequence {
    List(Value),
    Tuple(Value),
}

impl Sequence {
    fn from_value(value: Value) -> Option<Self> {
        if value.list_len().is_some() {
            Some(Self::List(value))
        } else if value.tuple_len().is_some() {
            Some(Self::Tuple(value))
        } else {
            None
        }
    }

    fn len(self) -> usize {
        match self {
            Self::List(value) => value.list_len().unwrap_or(0),
            Self::Tuple(value) => value.tuple_len().unwrap_or(0),
        }
    }

    fn item(self, index: usize) -> Option<Value> {
        match self {
            Self::List(value) => value.list_item(index),
            Self::Tuple(value) => value.tuple_item(index),
        }
    }
}

fn return_result(value: Number) -> bool {
    match value {
        Number::Integer(value) => {
            let mut roots = RootFrame::new();
            let value = roots.integer(value);
            return_value(value)
        }
        Number::Float(value) => return_number(value),
    }
}

/// The numbers of the first argument. Raises when there are none.
fn sample_argument(
    argc: c_int,
    stack: ffi::py_StackRef,
    empty: &'static std::ffi::CStr,
) -> Option<Vec<Number>> {
    let sequence = sequence_argument(argc, stack)?;
    if sequence.len() == 0 {
        type_error(empty);
        return None;
    }
    numeric_values(sequence)
}

unsafe extern "C" fn mean(argc: c_int, stack: ffi::py_StackRef) -> bool {
    sample_argument(argc, stack, c"mean requires at least one data point")
        .is_some_and(|values| return_result(statistics_core::mean(&values)))
}

unsafe extern "C" fn median(argc: c_int, stack: ffi::py_StackRef) -> bool {
    sample_argument(argc, stack, c"no median for empty data")
        .is_some_and(|mut values| return_result(statistics_core::median(&mut values)))
}

unsafe extern "C" fn median_low(argc: c_int, stack: ffi::py_StackRef) -> bool {
    sample_argument(argc, stack, c"no median for empty data")
        .is_some_and(|mut values| return_result(statistics_core::median_low(&mut values)))
}

unsafe extern "C" fn median_high(argc: c_int, stack: ffi::py_StackRef) -> bool {
    sample_argument(argc, stack, c"no median for empty data")
        .is_some_and(|mut values| return_result(statistics_core::median_high(&mut values)))
}

unsafe extern "C" fn mode(argc: c_int, stack: ffi::py_StackRef) -> bool {
    let Some(sequence) = sequence_argument(argc, stack) else {
        return false;
    };
    if sequence.len() == 0 {
        return type_error(c"mode requires at least one data point");
    }

    let mut unique_roots = RootFrame::new();
    let mut values: Vec<(Value, usize)> = Vec::new();
    for index in 0..sequence.len() {
        let Some(item) = sequence.item(index) else {
            return type_error(c"mode requires at least one data point");
        };
        let new_value = {
            let mut candidate_root = RootFrame::new();
            let candidate = candidate_root.copy(item);
            let mut found = false;
            for entry in &mut values {
                match entry.0.equals(candidate) {
                    Ok(true) => {
                        let Some(count) = entry.1.checked_add(1) else {
                            return value_error(c"too many observations");
                        };
                        entry.1 = count;
                        found = true;
                        break;
                    }
                    Ok(false) => {}
                    Err(()) => return false,
                }
            }
            if found {
                None
            } else {
                Some(candidate.snapshot())
            }
        };
        if let Some(snapshot) = new_value {
            if values.len() >= 256 {
                return value_error(c"too many unique values");
            }
            // No PocketPy operation occurs between dropping the candidate
            // frame and restoring its snapshot into the persistent frame.
            values.push((unique_roots.restore(snapshot), 1));
        }
    }

    let mut selected = None;
    let mut maximum_count = 0;
    for (value, count) in &values {
        if *count > maximum_count {
            maximum_count = *count;
            selected = Some(*value);
        }
    }
    selected.map_or_else(
        || value_error(c"mode requires at least one data point"),
        return_value,
    )
}

unsafe extern "C" fn variance(argc: c_int, stack: ffi::py_StackRef) -> bool {
    dispersion(argc, stack, true, false)
}

unsafe extern "C" fn pvariance(argc: c_int, stack: ffi::py_StackRef) -> bool {
    dispersion(argc, stack, false, false)
}

unsafe extern "C" fn stdev(argc: c_int, stack: ffi::py_StackRef) -> bool {
    dispersion(argc, stack, true, true)
}

unsafe extern "C" fn pstdev(argc: c_int, stack: ffi::py_StackRef) -> bool {
    dispersion(argc, stack, false, true)
}

fn dispersion(argc: c_int, stack: ffi::py_StackRef, sample: bool, square_root: bool) -> bool {
    let Some(sequence) = sequence_argument(argc, stack) else {
        return false;
    };
    let minimum = if sample { 2 } else { 1 };
    if sequence.len() < minimum {
        return type_error(if sample {
            c"variance requires at least two data points"
        } else {
            c"pvariance requires at least one data point"
        });
    }
    let Some(values) = numeric_values(sequence) else {
        return false;
    };
    if square_root {
        return return_number(statistics_core::deviation(&values, sample));
    }
    return_result(statistics_core::variance(&values, sample))
}

fn sequence_argument(argc: c_int, stack: ffi::py_StackRef) -> Option<Sequence> {
    // SAFETY: PocketPy supplies an active callback stack containing `argc` values.
    let arguments = unsafe { Arguments::from_raw(argc, stack) };
    if !arguments.require_arity(1, 1) {
        return None;
    }
    let Some(value) = arguments.get(0) else {
        crate::native::type_error(c"missing native argument");
        return None;
    };
    if let Some(sequence) = Sequence::from_value(value) {
        return Some(sequence);
    }
    type_error(c"expected data");
    None
}

/// Read the samples as numbers. A failed conversion leaves its exception.
fn numeric_values(sequence: Sequence) -> Option<Vec<Number>> {
    let mut values = Vec::with_capacity(sequence.len());
    for index in 0..sequence.len() {
        let item = sequence.item(index)?;
        values.push(match item.integer() {
            Some(value) => Number::Integer(value),
            None => Number::Float(item.cast_number().ok()?),
        });
    }
    Some(values)
}
