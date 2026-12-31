# behaviour: string.ascii_lowercase.has-26-letters
# behaviour: string.digits.has-10-digits
# behaviour: string.punctuation.has-32-signs
import string

print(string.ascii_lowercase, len(string.ascii_lowercase), string.ascii_lowercase.index("n"))
print(string.digits, string.punctuation, len(string.punctuation))
print("a-b_c!".translate(str.maketrans("", "", string.punctuation)), "x9".strip(string.digits))
