# behaviour: runtime.traceback.marks-the-part-of-the-line
# volatile: cwd
# known-failure: a traceback does not mark the part of the line that failed
# known-signature: stderr line 4: expected '          ^^^^^^^^^', got '  File "<cwd>/case.py", line 4, in total'
# known-failure[built]: a built app shows the file name alone, because the path on the computer that built it says nothing on another one
# known-signature[built]: stderr line 2: expected '  File "<cwd>/case.py", line 7, in <module>', got '  File "case.py", line 7, in <module>'
def total(items):
    return 10 + items["count"]


print(total({}))
