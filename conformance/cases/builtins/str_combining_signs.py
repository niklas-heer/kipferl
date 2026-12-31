# behaviour: builtins.str.isalpha.combining-signs-are-no-letters
# known-failure: about 1,300 combining signs count as letters
# known-signature: stdout line 1: expected '3633 False False False', got '3633 True True True'
# known-when: the text contains combining signs, as Thai or Hindi text does
for sign in "\u0e31\u093e\u0941\u064b\u05b0\u0bbe":
    print(ord(sign), sign.isalpha(), sign.isalnum(), ("a" + sign).isalpha())
