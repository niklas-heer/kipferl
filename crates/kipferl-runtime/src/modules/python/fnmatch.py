# translate() is adapted from CPython 3.12. See LICENSE-PSF.txt.

__all__ = ["filter", "fnmatch", "fnmatchcase", "translate"]


def translate(pat):
    """Translate a shell pattern to a regular expression."""
    from re import escape
    if not hasattr(pat, "__len__"):
        # The engine's len() raises AttributeError here.
        raise TypeError(f"object of type '{type(pat).__name__}' has no len()")
    STAR = "*STAR*"
    res = []
    i, n = 0, len(pat)
    while i < n:
        c = pat[i]
        i = i + 1
        if c == "*":
            # compress consecutive `*` into one
            if not res or res[-1] != STAR:
                res.append(STAR)
        elif c == "?":
            res.append(".")
        elif c == "[":
            j = i
            if j < n and pat[j] == "!":
                j = j + 1
            if j < n and pat[j] == "]":
                j = j + 1
            while j < n and pat[j] != "]":
                j = j + 1
            if j >= n:
                res.append("\\[")
            else:
                stuff = pat[i:j]
                if "-" not in stuff:
                    stuff = stuff.replace("\\", "\\\\")
                else:
                    chunks = []
                    k = i + 2 if pat[i] == "!" else i + 1
                    while True:
                        while k < j and pat[k] != "-":
                            k = k + 1
                        if k >= j:
                            break
                        chunks.append(pat[i:k])
                        i = k + 1
                        k = k + 3
                    chunk = pat[i:j]
                    if chunk:
                        chunks.append(chunk)
                    else:
                        chunks[-1] += "-"
                    # Remove empty ranges -- invalid in RE.
                    for k in range(len(chunks) - 1, 0, -1):
                        if chunks[k - 1][-1] > chunks[k][0]:
                            chunks[k - 1] = chunks[k - 1][:-1] + chunks[k][1:]
                            del chunks[k]
                    # Escape backslashes and hyphens for set difference (--).
                    # Hyphens that create ranges shouldn't be escaped.
                    stuff = "-".join([s.replace("\\", "\\\\").replace("-", "\\-")
                                      for s in chunks])
                # Escape set operations (&&, ~~ and ||).
                for c in "&~|":
                    stuff = stuff.replace(c, "\\" + c)
                i = j + 1
                if not stuff:
                    # Empty range: never match.
                    res.append("(?!)")
                elif stuff == "!":
                    # Negated empty range: match any character.
                    res.append(".")
                else:
                    if stuff[0] == "!":
                        stuff = "^" + stuff[1:]
                    elif stuff[0] in ("^", "["):
                        stuff = "\\" + stuff
                    res.append("[" + stuff + "]")
        else:
            res.append(escape(c))

    # Deal with STARs.
    inp = res
    res = []
    i, n = 0, len(inp)
    # Fixed pieces at the start?
    while i < n and inp[i] != STAR:
        res.append(inp[i])
        i += 1
    # Now deal with STAR fixed STAR fixed ...
    # For an interior `STAR fixed` pairing, we want to do a minimal
    # .*? match followed by `fixed`, with no possibility of backtracking.
    while i < n:
        i += 1
        if i == n:
            res.append(".*")
            break
        fixed = []
        while i < n and inp[i] != STAR:
            fixed.append(inp[i])
            i += 1
        fixed = "".join(fixed)
        if i == n:
            res.append(".*")
            res.append(fixed)
        else:
            res.append("(?>.*?" + fixed + ")")
    return "(?s:" + "".join(res) + ")\\Z"
