# behaviour: errno.errorcode.names-every-common-error
import errno
import os

NAMES = [
    "EPERM", "ENOENT", "EINTR", "EIO", "EBADF", "ECHILD", "EAGAIN", "EWOULDBLOCK", "EACCES",
    "EEXIST", "EXDEV", "ENOTDIR", "EISDIR", "EINVAL", "EMFILE", "ENOSPC", "EPIPE", "ENAMETOOLONG",
    "ENOTEMPTY", "ELOOP", "ENOTSUP", "EOPNOTSUPP", "EADDRINUSE", "ECONNREFUSED", "ECONNRESET", "ETIMEDOUT",
]
for name in NAMES:
    print(name, getattr(errno, name), errno.errorcode[getattr(errno, name)], os.strerror(getattr(errno, name)))
print(errno.EWOULDBLOCK == errno.EAGAIN)
