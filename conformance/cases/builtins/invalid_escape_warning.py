# behaviour: runtime.stderr.warns-once-about-the-escapes-of-a-string
# volatile: cwd
import re

print(re.findall("\[(\w+)\]\(", "[a](b) [c](d)"))
print("\d", "\s\s")
