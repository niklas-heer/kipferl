# behaviour: builtins.str.kinds-of-characters
tests = ["isalpha", "isdigit", "isdecimal", "isnumeric", "isalnum", "isspace", "isupper", "islower", "istitle", "isidentifier", "isprintable", "isascii"]
samples = ["ä", "Ä", "ß", "größe", "GRÖSSE", "Größe", "Größe Äpfel", "é1", "1", "²", "٣", "½", "Ⅷ", "東京", "привет", "Привет", "ª", "ǅ", "_ä", "ä b", "\u00a0", "\u2003\t", "\x1c", "\x85", "\u200b", "\u00ad", "\ufeff", "€", "😀", "\u0301", "\x7f", "\0", "", "a1", "A_b", "9a", "\ue000", "\u0378"]
for sample in map(str, samples):
    print([ord(letter) for letter in sample], [name for name in tests if getattr(sample, name)()])
