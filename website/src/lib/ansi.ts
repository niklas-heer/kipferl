export type Tone = "red" | "green" | "yellow" | "blue" | "cyan";
export interface Segment {
  /** Position in the text, which is a stable key for React. */
  start: number;
  text: string;
  bold: boolean;
  dim: boolean;
  tone?: Tone;
}

const tones: Record<string, Tone> = {
  "31": "red",
  "32": "green",
  "33": "yellow",
  "34": "blue",
  "36": "cyan",
};
const introducer = String.fromCharCode(27);
const codes = new RegExp(`${introducer}\\[([0-9;]*)([A-Za-z])`, "g");

/** Split the output of a command into parts with the style that a terminal gives them. */
export function parseAnsi(output: string): Segment[] {
  // A progress bar starts with a carriage return and clears the rest of its line.
  const text = output.replaceAll("\r", "");
  const segments: Segment[] = [];
  let style: Pick<Segment, "bold" | "dim" | "tone"> = {
    bold: false,
    dim: false,
  };
  let last = 0;
  const add = (end: number) => {
    if (end > last)
      segments.push({ start: last, text: text.slice(last, end), ...style });
  };
  for (const match of text.matchAll(codes)) {
    add(match.index);
    last = match.index + match[0].length;
    if (match[2] === "K") continue;
    if (match[2] !== "m")
      throw new Error(`Unknown terminal code ${match[0].slice(1)}`);
    for (const code of (match[1] || "0").split(";")) {
      if (code === "0") style = { bold: false, dim: false };
      else if (code === "1") style = { ...style, bold: true };
      else if (code === "2") style = { ...style, dim: true };
      else if (tones[code]) style = { ...style, tone: tones[code] };
      else throw new Error(`Unknown terminal style ${code}`);
    }
  }
  add(text.length);
  return segments;
}

export function plainText(output: string) {
  return parseAnsi(output)
    .map((segment) => segment.text)
    .join("");
}
