# behaviour: traceback.format_exception.returns-lines
# behaviour: traceback.format_exception_only.has-notes-and-places
# behaviour: traceback.print_exception.writes-to-a-file
# behaviour: traceback.print_tb.writes-to-a-file
# behaviour: logging.exception.shows-the-chain
# volatile: cwd
# known-failure[built]: a built app shows the file name alone, because the path on the computer that built it says nothing on another one
# known-signature[built]: stderr line 3: expected '  File "<cwd>/case.py", line 36, in <module>', got '  File "case.py", line 36, in <module>'
# known-about[built]: traceback.format_exception
# known-when[built]: something needs the full path of the source file
import io
import logging
import sys
import traceback

noted = ValueError("text\nmore")
noted.add_note("first\nsecond")
noted.add_note("")
for error in (noted, KeyError("k"), KeyError(), SyntaxError("bad"), SystemExit(3)):
    print(traceback.format_exception_only(error), traceback.format_exception_only(type(error), error))
print(traceback.format_exception(None), traceback.format_exception(ValueError, ValueError(1), None))
for wrong in (lambda: traceback.format_exception(5), lambda: traceback.format_exception(ValueError(1), ValueError(1))):
    try:
        print(wrong())
    except (TypeError, ValueError) as error:
        print(type(error).__name__, error)


def convert():
    try:
        int("a")
    except ValueError as error:
        print("caught", type(error).__name__, error.args)
        raise RuntimeError("cannot convert") from error


logging.basicConfig(format="%(levelname)s %(message)s")
text = io.StringIO()
try:
    convert()
except RuntimeError as error:
    traceback.print_exception(error, file=text)
    traceback.print_tb(error.__traceback__, file=text)
    error.__cause__ = None
    logging.exception("failed")
    logging.error("given", exc_info=error)
    logging.error("without frames", exc_info=(type(error), error, None))
print([line for line in text.getvalue().split("\n") if "int(" not in line], file=sys.stderr)
print(traceback.format_exc(), file=sys.stderr)
