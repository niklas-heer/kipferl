# behaviour: builtins.str.letter-case-beyond-ascii
for text in ["größe", "ÄÖÜ", "aüb", "straße", "éa É", "ΟΔΟ", "привет", "x😀y", "İ", "plain Text", "ä1ö", ""]:
    print([text.upper(), text.lower(), text.title(), text.capitalize(), text.swapcase(), text.casefold()])
    print([len(text.upper()), text.upper().isupper(), text.lower().islower(), sorted([text, text.upper()], key=str.lower)])
print("ΟΔΟΣ ΣΑΣ".lower(), "ΟΔΟΣ ΣΑΣ".title(), "ΟΔΟΣ".capitalize(), "ΟΔΟΣ".casefold())
