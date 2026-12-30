# behaviour: shlex.shlex.reads-tokens-with-punctuation
import shlex

lexer = shlex.shlex("a && b || c; d >'e f' | g", posix=True, punctuation_chars=True)
print(list(lexer))
lexer = shlex.shlex("key = value # note\nother='x y'")
print(lexer.get_token(), lexer.get_token(), lexer.get_token(), lexer.lineno, list(lexer))
lexer = shlex.shlex("one,two three", posix=True)
lexer.whitespace += ","
lexer.whitespace_split = True
print(list(lexer))
