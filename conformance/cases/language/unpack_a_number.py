# behaviour: runtime.stderr.names-the-type-that-cannot-be-unpacked
# volatile: traceback
# known-failure: unpacking an object that is no iterable gives the error text of a for loop
# known-signature: TypeError: 'int' object is not iterable
# known-when: the program shows or compares the text of the error
def size():
    return 5


width, height = size()
