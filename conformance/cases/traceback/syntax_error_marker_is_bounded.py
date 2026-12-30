# behaviour: traceback.format_exception_only.keeps-the-marker-inside-the-line
import traceback

for offset in (1, 3, 9, 10**12):
    error = SyntaxError("bad")
    error.filename, error.lineno, error.text = "app.py", 3, "  a\tb = c\n"
    error.msg, error.offset, error.end_offset = "bad", offset, offset
    print(offset, traceback.format_exception_only(error))
