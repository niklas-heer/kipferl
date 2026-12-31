# behaviour: textwrap.dedent.removes-the-common-margin
# behaviour: textwrap.indent.skips-empty-lines
# behaviour: textwrap.wrap.breaks-between-words
import textwrap

for text in ("  a\n    b\n\n  c\n", "\ta\n  b", "a\n  b", "   \n  x\n", "", "\n  one\n  two"):
    print(repr(textwrap.dedent(text)))
print(repr(textwrap.indent("a\n\n  \nb", "> ")), repr(textwrap.indent("a\n\nb\n", "- ", lambda line: True)), repr(textwrap.indent("", "x")))
words = "The quick brown fox jumps over the well-known extraordinarily lazy dog."
for width in (10, 20, 80):
    print(textwrap.wrap(words, width))
print(textwrap.wrap(words, 12, break_long_words=False, break_on_hyphens=False), textwrap.wrap("  a  b \n c  ", 80), textwrap.wrap(""))
print(textwrap.wrap(words, 24, initial_indent="* ", subsequent_indent="  ", max_lines=2, placeholder=" ..."))
try:
    textwrap.wrap("a", 0)
except ValueError as error:
    print(error)
