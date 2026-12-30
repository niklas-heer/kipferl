# behaviour: builtins.slice.one-to-three-arguments
for part in [slice(2), slice(1, 3), slice(None, None, -1), slice(None), slice(1, None)]:
    print(part, part.start, part.stop, part.step, "aä€b"[part], [1, 2, 3, 4][part])
for arguments in [(), (1, 2, 3, 4)]:
    try:
        slice(*arguments)
    except TypeError as error:
        print(error)
