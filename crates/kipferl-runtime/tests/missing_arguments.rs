//! A native function reads its arguments from the stack, so one that does not count them first reads
//! what an earlier call left there. Test builds put values behind the arguments that end the
//! process when a function uses them (`K_CHECK_ARGUMENTS` in `pocketpy/kipferl/stack.c`).

use std::process::Command;

/// Modules or objects, a number of arguments, and the functions that need at least so many or
/// refuse None for them.
const FUNCTIONS: &str = "
_csv | 1 | dialect
_csv | 3 | join parser
_datetime | 1 | civil load_zone parse_date parse_datetime parse_time total
_datetime | 2 | at_utc floor from_seconds iso_week ratio strptime
_datetime | 3 | at_local check_date check_time day_of_year divide format_date format_offset
_datetime | 3 | format_time from_iso_week multiply strftime
_deflate | 1 | compressor
_json | 1 | encode_basestring encode_basestring_ascii
_json | 2 | skip_blank
_json | 3 | encode scan scanstring
_kipferl_frames | 1 | caller frame
_statistics | 1 | erf fsum
_statistics | 2 | deviation quotient sumprod variance
_statistics | 3 | root_spread spread
abc | 1 | _is_abstract_base _is_runtime_protocol
abc | 3 | _isinstance _issubclass
ansi | 1 | bg fg
ansi | 3 | rgb
args | 1 | get has int_value parse value
base64 | 1 | b64decode b64encode urlsafe_b64decode urlsafe_b64encode
binascii | 1 | a2b_base64 a2b_hex b2a_base64 b2a_hex crc32 hexlify unhexlify
builtins | 1 | __import__ abs ascii bin callable chr eval exec format hash hex id iter len oct open
builtins | 1 | ord repr round sum
builtins | 2 | delattr divmod getattr hasattr
builtins | 3 | _kipferl_powmod _set_add _set_contains _set_discard _set_hash _set_len _set_remove
builtins | 3 | _set_repr compile isinstance issubclass next setattr
copy | 1 | copy deepcopy
dis | 3 | dis
enum | 1 | _plain_repr
enum | 2 | _plain_getitem
fnmatch | 2 | filter fnmatch fnmatchcase
fnmatch | 3 | _match_parts
gc | 1 | is_tracked
grp | 1 | _find
gzip | 1 | crc32
hashlib | 3 | _digest
heapq | 1 | heapify heappop
heapq | 2 | heappush heappushpop heapreplace
hmac | 2 | compare_digest
hmac | 3 | _hmac_digest
http.client | 3 | _request
importlib | 3 | _reload reload
input | 1 | confirm password prompt
input | 2 | multiselect select
inspect | 1 | _is_generator_function _signature_data is_user_defined_type
io | 1 | open
itertools | 1 | tee
kdl | 1 | _dumps _loads
logging | 1 | _caller _frame
math | 1 | acos acosh asin asinh atan atanh cbrt ceil cos cosh degrees erf erfc exp exp2 expm1 fabs
math | 1 | factorial floor frexp fsum gamma isfinite isinf isnan isqrt lgamma log log10 log1p log2
math | 1 | modf perm prod radians sin sinh sqrt tan tanh trunc ulp
math | 2 | atan2 comb copysign dist fmod isclose ldexp nextafter pow remainder sumprod
os | 1 | _exit chdir chroot close dup fchdir fdatasync fsdecode fsencode fspath fstat fsync
os | 1 | get_blocking get_inheritable getpgid getsid isatty lstat major minor mkdir mkfifo mknod nice
os | 1 | readlink remove rmdir setegid seteuid setgid setuid stat statvfs strerror sysconf system
os | 1 | tcgetpgrp ttyname umask unlink unsetenv urandom utime
os | 2 | ftruncate write
os | 2 | access chmod closerange dup2 execv fchmod getpriority getxattr kill killpg link makedev open
os | 2 | putenv read removexattr rename replace set_blocking set_inheritable setpgid setregid
os | 2 | setreuid symlink tcsetpgrp truncate waitpid
os | 3 | chown fchown lchown lockf lseek pread pwrite setpriority setxattr
os.path | 1 | _kipferl_fspath _kipferl_parse abspath basename commonpath dirname exists expanduser
os.path | 1 | expandvars getatime getctime getmtime getsize isabs isdir isfile isjunction islink
os.path | 1 | ismount join lexists normcase normpath realpath relpath split splitdrive splitext
os.path | 1 | splitroot
os.path | 2 | _kipferl_less samefile sameopenfile samestat
os.path | 3 | commonprefix
pathlib | 1 | _parse
pathlib | 2 | _less
pathlib | 3 | _match_parts
pickle | 1 | _read _write
pickle | 3 | _find_class
posix | 1 | _exit chdir chroot close dup fchdir fdatasync fsdecode fsencode fstat fsync get_blocking
posix | 1 | get_inheritable getpgid getsid isatty lstat major minor mkdir mkfifo mknod nice readlink
posix | 1 | remove rmdir setegid seteuid setgid setuid stat statvfs strerror sysconf system tcgetpgrp
posix | 1 | ttyname umask unlink unsetenv urandom utime
posix | 2 | access chmod closerange dup2 execv fchmod ftruncate getpriority getxattr kill killpg link
posix | 2 | makedev open putenv read removexattr rename replace set_blocking set_inheritable setpgid
posix | 2 | setregid setreuid symlink tcsetpgrp truncate waitpid
posix | 3 | chown execve fchown lchown lockf lseek pread pwrite setpriority setxattr
posixpath | 1 | _kipferl_fspath _kipferl_parse abspath basename commonpath dirname exists expanduser
posixpath | 1 | expandvars getatime getctime getmtime getsize isabs isdir isfile isjunction islink
posixpath | 1 | ismount join lexists normcase normpath realpath relpath split splitdrive splitext
posixpath | 1 | splitroot
posixpath | 2 | _kipferl_less samefile sameopenfile samestat
posixpath | 3 | commonprefix
pwd | 1 | _find
random | 1 | getrandbits
re | 1 | escape
re | 2 | _native_compile
secrets | 1 | randbelow
shlex | 1 | _find_unsafe
shutil | 1 | _remove_tree
shutil | 2 | _copy_data
shutil | 3 | _copy_attributes
signal | 1 | alarm getitimer raise_signal strsignal
signal | 2 | default_int_handler setitimer
sqlite3 | 3 | _close _open _run _script _start _status
statistics | 1 | exp fabs log sqrt
struct | 1 | calcsize
struct | 2 | unpack
struct | 3 | _pack
subprocess | 3 | _advance _decode _encode _outputs _process_id _spawn _transfer _wait
sys | 1 | setrecursionlimit
sys | 2 | _kipferl_compile_module
sys | 3 | _kipferl_packed_program
tarfile | 1 | bltn_open crc32
term | 3 | raw_mode
time | 1 | clock_getres clock_gettime clock_gettime_ns sleep strptime
time | 3 | _checked _strftime mktime
toml | 1 | _dumps _loads
tomllib | 2 | _loads
traceback | 1 | format_exception format_tb print_exception print_tb
traceback | 3 | format_exception_only
tui | 1 | box error info spinner_frame style success visible_len warning
typing | 2 | cast
typing | 3 | _union
unicodedata | 1 | category combining decomposition east_asian_width
unicodedata | 2 | is_normalized normalize
urllib.parse | 1 | _ip_version _unquote
urllib.parse | 2 | _quote
warnings | 1 | _frame
yaml | 1 | _dumps _loads
zipfile | 1 | crc32
'text' | 1 | __add__ __contains__ __eq__ __ge__ __getitem__ __gt__ __le__ __lt__ __mod__ __mul__
'text' | 1 | __ne__ __rmul__ center count endswith find format_map index join ljust maketrans
'text' | 1 | partition removeprefix removesuffix rfind rindex rjust rpartition startswith translate
'text' | 1 | zfill
'text' | 2 | replace
'text' | 3 | __new__
(1,) | 1 | __add__ __contains__ __eq__ __ge__ __getitem__ __gt__ __le__ __lt__ __mul__ __ne__
(1,) | 1 | __rmul__ count index
(1,) | 3 | __new__
(i for i in [1]) | 1 | __eq__ __ne__ send
(i for i in [1]) | 3 | __new__ throw
... | 1 | __eq__ __ne__
... | 3 | __new__
1 | 1 | __add__ __and__ __divmod__ __eq__ __floordiv__ __ge__ __gt__ __le__ __lshift__ __lt__ __mod__
1 | 1 | __mul__ __ne__ __new__ __or__ __pow__ __rshift__ __sub__ __truediv__ __xor__ from_bytes
1.5 | 1 | __add__ __divmod__ __eq__ __floordiv__ __ge__ __gt__ __le__ __lt__ __mod__ __mul__ __ne__
1.5 | 1 | __pow__ __sub__ __truediv__ fromhex
1.5 | 3 | __new__
None | 1 | __eq__ __ne__
None | 3 | __new__
StopIteration() | 1 | __eq__ __ne__ add_note with_traceback
StopIteration() | 3 | __new__
True | 1 | __add__ __and__ __divmod__ __eq__ __floordiv__ __ge__ __gt__ __le__ __lshift__ __lt__
True | 1 | __mod__ __mul__ __ne__ __or__ __pow__ __rshift__ __sub__ __truediv__ __xor__ from_bytes
True | 3 | __new__
UnicodeDecodeError('utf-8', b'a', 0, 1, 'x') | 1 | __eq__ __ne__ add_note with_traceback
UnicodeDecodeError('utf-8', b'a', 0, 1, 'x') | 3 | __new__
ValueError() | 1 | __eq__ __ne__ add_note with_traceback
ValueError() | 3 | __new__
[1] | 1 | __add__ __contains__ __delitem__ __eq__ __ge__ __getitem__ __gt__ __le__ __lt__ __mul__
[1] | 1 | __ne__ __rmul__ append count extend index remove
[1] | 2 | __setitem__ insert
[1] | 3 | __new__
[].append | 1 | __eq__ __ne__
[].append | 3 | __new__
b'ab' | 1 | __add__ __contains__ __eq__ __ge__ __getitem__ __gt__ __le__ __lt__ __mod__ __mul__
b'ab' | 1 | __ne__ __rmul__ center count endswith find fromhex index ljust partition removeprefix
b'ab' | 1 | removesuffix rfind rindex rjust rpartition startswith translate zfill
b'ab' | 2 | maketrans replace
b'ab' | 3 | __new__ join
dict | 1 | __new__
dict | 2 | __eq__ __ne__ __or__
globals() | 1 | __contains__ __delitem__ __eq__ __getitem__ __ne__ __or__ get pop setdefault
globals() | 2 | __setitem__
globals() | 3 | __new__
int | 1 | __hash__ __new__
int | 2 | __eq__ __ne__ __or__
iter([1]) | 1 | __eq__ __ne__
iter([1]) | 3 | __new__
iter({1: 2}) | 1 | __eq__ __ne__
iter({1: 2}) | 3 | __new__
len | 1 | __eq__ __ne__
len | 3 | __new__
(lambda: 0) | 1 | __get__
classmethod(len) | 1 | __get__
staticmethod(len) | 1 | __get__
object() | 1 | __eq__ __ne__
object() | 2 | __delattr__ __getattribute__
object() | 3 | __new__ __setattr__
print | 1 | __eq__ __ne__
print | 3 | __new__
property(len) | 1 | __delete__ __eq__ __get__ __ne__ deleter getter setter
property(len) | 2 | __set__
property(len) | 3 | __new__
range(3) | 1 | __contains__ __eq__ __getitem__ __ne__ count index
range(3) | 3 | __new__
slice(1, 2) | 1 | __eq__ __ne__
slice(1, 2) | 3 | __new__
type | 1 | __hash__ __subclasses__ mro
type | 2 | __eq__ __ne__ __or__ __ror__
type | 3 | __new__
{1: 2}.items() | 1 | __and__ __contains__ __eq__ __ge__ __gt__ __le__ __lt__ __ne__ __or__ __rand__
{1: 2}.items() | 1 | __ror__ __rsub__ __rxor__ __sub__ __xor__ isdisjoint
{1: 2}.items() | 3 | __copy__ __deepcopy__ __new__
{1: 2}.keys() | 1 | __and__ __contains__ __eq__ __ge__ __gt__ __le__ __lt__ __ne__ __or__ __rand__
{1: 2}.keys() | 1 | __ror__ __rsub__ __rxor__ __sub__ __xor__ isdisjoint
{1: 2}.keys() | 3 | __copy__ __deepcopy__ __new__
{1: 2}.values() | 1 | __eq__ __ne__
{1: 2}.values() | 3 | __copy__ __deepcopy__ __new__
{} | 1 | __contains__ __delitem__ __eq__ __getitem__ __ne__ __new__ __or__ fromkeys get pop
{} | 1 | setdefault
{} | 2 | __setitem__
";

const PROGRAM: &str = r"
import os
import sys

for line in os.environ['FUNCTIONS'].strip().split('\n'):
    owner, needed, names = line.split(' | ')
    try:
        exec('import ' + owner)
        value = sys.modules[owner]
    except (ImportError, SyntaxError):
        try:
            value = eval(owner)
        except NameError:
            continue  # a module of another profile or system
    for name in names.split(' '):
        function = getattr(value, name, None)
        if function is None:
            continue  # a function of another profile or system
        for count in range(int(needed)):
            print('calling', owner, name, count, file=sys.stderr)
            try:
                function(*[None] * count)
                print(owner, name, 'accepts', count, 'arguments')
            except TypeError:
                pass
print('done')
";

#[test]
fn native_functions_count_their_arguments_before_they_read_them() {
    let output = Command::new(env!("CARGO_BIN_EXE_pocketpy-kipferl"))
        .args(["-c", PROGRAM])
        .env("FUNCTIONS", FUNCTIONS)
        .output()
        .expect("run the runtime");
    let errors = String::from_utf8_lossy(&output.stderr);
    let last: Vec<&str> = errors.lines().rev().take(3).collect();
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "done\n",
        "{last:?}"
    );
}
