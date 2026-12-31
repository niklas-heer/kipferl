export interface Token {
  start: number;
  text: string;
  kind?: "keyword" | "string" | "comment" | "number";
}

const pattern =
  /(?<comment>#.*)|(?<string>\b[fr]?"[^"\n]*"|"[^"\n]*")|(?<keyword>\b(?:import|from|as|def|return|for|in|if|or|and|not|else|async|await|with|print)\b)|(?<number>\b\d+(?:\.\d+)?\b)/g;

/** Enough of Python to colour the short scripts of the homepage. */
export function pythonTokens(source: string): Token[] {
  const tokens: Token[] = [];
  let last = 0;
  for (const match of source.matchAll(pattern)) {
    if (match.index > last)
      tokens.push({ start: last, text: source.slice(last, match.index) });
    const kind = Object.entries(match.groups ?? {}).find(
      ([, text]) => text !== undefined,
    )?.[0] as Token["kind"];
    tokens.push({ start: match.index, text: match[0], kind });
    last = match.index + match[0].length;
  }
  if (last < source.length)
    tokens.push({ start: last, text: source.slice(last) });
  return tokens;
}
