# behaviour: runtime.traceback.marks-the-part-of-the-line
# volatile: cwd
# known-failure: the frame of the program itself has no ', in <module>'
# known-signature: stderr line 2: expected '  File "<cwd>/case.py", line 7, in <module>', got '  File "case.py", line 7'
def total(items):
    return 10 + items["count"]


print(total({}))
