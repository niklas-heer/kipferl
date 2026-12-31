// @ts-expect-error Bun supplies test types at runtime.
import { expect, test } from "bun:test";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { parseAnsi, plainText } from "../lib/ansi";
import { readRecorded } from "../lib/home-data";
import { pythonTokens } from "../lib/python-tokens";
import bakery from "./bakery.json";

const recorded = readRecorded();
const read = (name: string) => readFileSync(new URL(name, import.meta.url));

test("no script changed after the last recording", () => {
  for (const [name, hash] of Object.entries(recorded.scripts))
    expect({
      name,
      hash: createHash("sha256").update(read(name)).digest("hex"),
    }).toEqual({ name, hash });
});

test("both recordings come from the same Kipferl", () => {
  expect(bakery.kipferl).toBe(recorded.kipferl);
  expect(recorded.kipferl).toMatch(/^\d+\.\d+\.\d+$/);
});

test("the page can show every recorded output", () => {
  const introducer = String.fromCharCode(27);
  for (const { command, output } of Object.values(recorded.commands).flat()) {
    expect(command.length).toBeGreaterThan(0);
    const segments = parseAnsi(output);
    expect(segments.length).toBeGreaterThan(0);
    expect(plainText(output)).not.toContain(introducer);
  }
});

test("colours split the text and keep every other character", () => {
  const green = "\u001b[1;32m✓ \u001b[0mdone\u001b[K";
  expect(parseAnsi(green)).toEqual([
    { start: 7, text: "✓ ", bold: true, dim: false, tone: "green" },
    { start: 13, text: "done", bold: false, dim: false },
  ]);
  expect(() => parseAnsi("\u001b[2J")).toThrow("Unknown terminal code");
  expect(() => parseAnsi("\u001b[95mpink")).toThrow("Unknown terminal style");
});

test("highlighting keeps the scripts as they are", () => {
  for (const name of Object.keys(recorded.scripts)) {
    const source = read(name).toString();
    const tokens = pythonTokens(source);
    expect(tokens.map(({ text }) => text).join("")).toBe(source);
    expect(tokens.some(({ kind }) => kind === "keyword")).toBe(true);
  }
});
