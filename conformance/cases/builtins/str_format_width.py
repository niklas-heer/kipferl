# behaviour: builtins.format.width-and-precision-in-characters
texts = ['aüb"c"', "ä€b€", "x😀y😀", "ae\u0301b e\u0301", "plain text", ""]
for text in texts:
    print([format(text, spec) for spec in ["5", "<7", ">7", "^7", "€^8", "😀>8", ".2", ".1", "6.2", "*<6.3", ".0"]])
    print([spec % text for spec in ["%5s", "%-7s|", "%.2s", "%7.2s", "%-7.1s|"]])
    print(f"{text:>8}|{text!r:>12}|{text:{6}.{2}}", "{:>8}|{:^{w}.{p}}".format(text, text, w=7, p=2))
