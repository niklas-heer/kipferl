# behaviour: syntax.NamedExpr.names-the-subject-of-a-match
match total := 2 + 3:
    case 5:
        print("five", total)
match first := 1, *[2, 3]:
    case (1, *rest):
        print(first, rest)
print({(key := "a"): 1}, key)
