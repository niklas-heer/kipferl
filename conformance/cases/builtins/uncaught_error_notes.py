# behaviour: builtins.BaseException.add_note.ends-the-output-of-an-uncaught-error
# volatile: traceback
error = ValueError("wrong")
error.add_note("in line 3")
error.add_note("of the file")
raise error
