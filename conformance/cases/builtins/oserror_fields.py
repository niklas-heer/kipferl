# behaviour: builtins.OSError.fields-that-a-program-sets
for args in ("m",), (), (2, "x"), (2, "x", "f"), (2, "x", None), ("a", "b", "c", "d"), (None, None), (None, "t"), ("m", "n", "f", None, "g"):
    e = OSError(*args)
    print(args, str(e), repr(e), e.filename)
    e.filename = "p"
    print(str(e))
    e.filename2 = "q"
    print(str(e))
    e.filename = None
    print(str(e))
    e.filename2 = None
    print(str(e))
    e.errno = None
    print(str(e))
    e.strerror = 4
    print(str(e))
e = OSError("m")
e.filename = "p"
del e.filename
print(str(e), e.filename)
e = OSError("m")
e.errno = 5
print(str(e))
e.strerror = "s"
print(str(e))
