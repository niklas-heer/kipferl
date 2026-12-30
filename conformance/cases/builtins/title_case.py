# behaviour: builtins.str.capitalize.first-letter-gets-title-case
words = ("ß", "ßa ßB", "ǆungla ǆ", "ŉx", "ﬁn ﬀ", "ᾳ ᾀ ᾲ", "ΑΣ ΣΑΣ", "აბ", "ı i̇ İ", "they're bill's", "3rd 1a2b", "", "և")
for word in words:
    print(ascii(word), ascii(word.capitalize()), ascii(word.title()), word.title().istitle())
print(ascii("a\ud800b".title()), ascii("a\ud800B".capitalize()), ascii("\ud800ab".title()))
