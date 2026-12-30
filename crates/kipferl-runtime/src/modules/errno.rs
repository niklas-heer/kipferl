use crate::native::{NativeIntConstant, NativeModule, NativeModuleKind, RootFrame, Value};

macro_rules! constants {
    ($($name:ident)*) => {
        &[$(NativeIntConstant {
            name: match std::ffi::CStr::from_bytes_with_nul(
                concat!(stringify!($name), "\0").as_bytes(),
            ) {
                Ok(name) => name,
                Err(_) => c"",
            },
            value: libc::$name as i64,
        }),*]
    };
}

const CONSTANTS: &[NativeIntConstant] = constants! {
    EPERM ENOENT ESRCH EINTR EIO ENXIO E2BIG ENOEXEC EBADF ECHILD EAGAIN ENOMEM EACCES EFAULT
    ENOTBLK EBUSY EEXIST EXDEV ENODEV ENOTDIR EISDIR EINVAL ENFILE EMFILE ENOTTY ETXTBSY EFBIG
    ENOSPC ESPIPE EROFS EMLINK EPIPE EDOM ERANGE EDEADLK ENAMETOOLONG ENOLCK ENOSYS ENOTEMPTY
    ELOOP EIDRM ENOMSG ENOSTR ENODATA ETIME ENOSR EREMOTE ENOLINK EPROTO EMULTIHOP EBADMSG
    EOVERFLOW EILSEQ EUSERS ENOTSOCK EDESTADDRREQ EMSGSIZE EPROTOTYPE ENOPROTOOPT
    EPROTONOSUPPORT ESOCKTNOSUPPORT EOPNOTSUPP EPFNOSUPPORT EAFNOSUPPORT EADDRINUSE
    EADDRNOTAVAIL ENETDOWN ENETUNREACH ENETRESET ECONNABORTED ECONNRESET ENOBUFS EISCONN
    ENOTCONN ESHUTDOWN ETOOMANYREFS ETIMEDOUT ECONNREFUSED EHOSTDOWN EHOSTUNREACH EALREADY
    EINPROGRESS ESTALE EDQUOT ECANCELED EOWNERDEAD ENOTRECOVERABLE
};

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"errno",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: CONSTANTS,
    type_aliases: &[],
    initializer: Some(initialize),
};

#[expect(
    clippy::expect_used,
    reason = "The initializer just created errorcode; constant errno names are short ASCII C strings and fit the VM string length."
)]
fn initialize(module: Value) {
    let mut roots = RootFrame::new();
    let errorcode = roots.dict();
    module.set_attribute(c"errorcode", errorcode);
    drop(roots);

    let errorcode = module
        .attribute(c"errorcode")
        .expect("errno.errorcode was just installed");
    for constant in CONSTANTS {
        let mut roots = RootFrame::new();
        let name = roots
            .string(constant.name.to_str().expect("errno names are UTF-8"))
            .expect("short errno name fits PocketPy");
        let name = name.snapshot();
        let key = roots.integer(constant.value);
        assert!(
            errorcode.dict_set(key, name.value()),
            "errno reverse mapping insertion"
        );
    }
}
