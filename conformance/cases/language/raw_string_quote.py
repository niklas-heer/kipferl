# behaviour: syntax.Constant.raw-string-keeps-an-escaped-quote
print(r"(['\"])x", len(r'\''), repr(r"\"\\"))
