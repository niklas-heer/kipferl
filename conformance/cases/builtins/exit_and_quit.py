# behaviour: builtins.exit.raises-system-exit
# behaviour: builtins.quit.raises-system-exit
for leave in (exit, quit):
    for arguments in ((), (None,), (3,), ("text",), ((1, 2),)):
        try:
            leave(*arguments)
        except SystemExit as error:
            print(repr(error.code))
exit(4)
