# behaviour: builtins.compile.optimize-leaves-out-checks
# behaviour: builtins.exec.runs-optimized-code
SOURCE = '''
def buy(count):
    "Buy something."
    assert count > 0, "nothing to buy"
    return count, __debug__


print(buy.__doc__)
try:
    print(buy(0))
except AssertionError as error:
    print("AssertionError", error)
'''

for level in (-1, 0, 1, 2):
    print("optimize", level)
    exec(compile(SOURCE, "<shop>", "exec", optimize=level))

try:
    compile("1", "<shop>", "eval", optimize=3)
except ValueError as error:
    print(error)
