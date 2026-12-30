# behaviour: syntax.Name.match-case-and-type-are-ordinary-names
# known-failure: match and case are reserved words
# known-signature: SyntaxError: expected an expression, got =
match = [1, 2]
case = match[0]
type = case + len(match)
print(match, case, type)
match[0] = 5
print(match)
