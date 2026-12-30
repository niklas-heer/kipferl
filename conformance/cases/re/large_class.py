# behaviour: re.compile.classes-with-many-characters
import re

letters = "".join([chr(0x4E00 + 2 * index) for index in range(20000)])
pattern = re.compile("[" + letters + "a-c]")
print([bool(pattern.match(letter)) for letter in "\u4e00\u4e01\u4e02abd"], len(pattern.findall(letters)))
print(re.findall("[^" + letters + "]", "\u4e00\u4e01x"), re.findall("(?i)[B-Dx\u0434\u01c5]", "abcdeX\u0414\u0435\u01c4\u01c6"))
print(re.findall("[aa]", "aba"), re.findall("[^aaa]", "aba"), re.findall("[a-cb-dz-z]", "abcdez"))
