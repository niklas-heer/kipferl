# behaviour: builtins.exit.takes-code-by-name
# behaviour: builtins.quit.takes-code-by-name
for leave in (exit, quit):
    for options in ({"code": 3}, {"code": None}, {"code": "text"}, {}):
        try:
            leave(**options)
        except SystemExit as error:
            print(error.code, error.args)
    try:
        leave(4)
    except SystemExit as error:
        print(error.code)
    try:
        leave(status=1)
    except TypeError as error:
        print(type(error).__name__)

exit(code=0)
