# behaviour: builtins.complex.reads-text
texts = """1+2j|(1+2j)| ( 1+2j ) |1 +2j|j|-j|+J|1-j|(j)|()||1.5|1e3j|1e3+1e-3j|inf|-inf-nanj|infinity+1j|1_0+2_0j|1__0|1_|1_j|1+_2j
|\u00a01j\u2003|\u0661+\u0662j|1jj|1+2|1+2j3|(1+2j|1+2j)|0x1|1.j|.5j|.|1e|++1j|1+-2j|\u00e9|a|1+|1e400|-0.0|-0j|-0.0-0.0j""".split("|")
for text in texts:
    try:
        print(ascii(text), complex(text))
    except ValueError as error:
        print(ascii(text), ascii(str(error)))
