# behaviour: builtins.str.isnumeric.chinese-numerals
# known-failure: about 80 Chinese numerals do not count as numeric
# known-signature: stdout line 1: expected '19968 True False True', got '19968 False False True'
# known-when: the text contains Chinese numerals
for sign in "\u4e00\u4e8c\u4e09\u5341\u767e\u5343\u842c\u58f9":
    print(ord(sign), sign.isnumeric(), sign.isdigit(), sign.isalnum())
