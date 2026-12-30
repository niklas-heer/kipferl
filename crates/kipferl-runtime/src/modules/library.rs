//! Standard library modules in Python that only the full runtime has.

use super::py_api;
use super::python_modules::python_module;
use crate::native::{NativeModule, NativeModuleKind};

python_module!(CALENDAR, c"calendar", "python/calendar.py");
python_module!(FILEINPUT, c"fileinput", "python/fileinput.py");
python_module!(GETOPT, c"getopt", "python/getopt.py");
python_module!(OPTPARSE, c"optparse", "python/optparse.py");
python_module!(PPRINT, c"pprint", "python/pprint.py");
