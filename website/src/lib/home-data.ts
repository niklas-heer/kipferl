import { readFileSync } from "node:fs";
import path from "node:path";

// Everything the homepage states as a fact comes from a file of the repository.
// This module reads them while the site is built. Only the few values that the
// page shows reach the browser.

export interface Command {
  command: string;
  output: string;
}
type Group = "build" | "check" | "release" | "terminal";
export interface Recorded {
  kipferl: string;
  system: string;
  app_bytes: number;
  scripts: Record<string, string>;
  commands: Record<Group, Command[]>;
}
export interface Timing {
  script: string;
  title: string;
  cpython_ms: number;
  kipferl_ms: number;
  app_bytes: number;
  starts: number;
}
export interface StartTimes {
  date: string;
  kipferl: string;
  python: string;
  machine: { processor: string; system: string; architecture: string };
  programs: Timing[];
  calculation: Timing;
}
export interface Compatibility {
  python: string;
  targets: string[];
  behaviours: { passing: number; failing: number };
  scripts: { passing: number; total: number };
}
export interface Video {
  version: string;
  seconds: number;
  source: string;
  poster: string;
  chapters: { title: string; detail: string; time: number }[];
}

function read(...parts: string[]) {
  return readFileSync(path.join(process.cwd(), ...parts), "utf8");
}
function json(...parts: string[]) {
  return JSON.parse(read(...parts));
}
function positive(value: unknown, name: string): number {
  if (typeof value !== "number" || !(value > 0))
    throw new Error(`${name} is not a positive number`);
  return value;
}

export function readRecorded(): Recorded {
  return json("src/examples/recorded.json");
}

export function readScript(name: string) {
  return read("src/examples", name).trimEnd();
}

export function readStartTimes(): StartTimes {
  const data: StartTimes = json("..", "benchmarks/startup_cpython.json");
  for (const row of [...data.programs, data.calculation]) {
    positive(row.cpython_ms, `cpython_ms of ${row.script}`);
    positive(row.kipferl_ms, `kipferl_ms of ${row.script}`);
  }
  return data;
}

export function readCompatibility(): Compatibility {
  const { python, evidence, summary } = json("..", "conformance/status.json");
  const targets = evidence.map((entry: { target: string }) => entry.target);
  return {
    python,
    targets: [...new Set<string>(targets)].sort(),
    behaviours: {
      passing: positive(summary.behaviours.passing, "passing behaviours"),
      failing: positive(summary.behaviours.failing, "failing behaviours"),
    },
    scripts: {
      passing: positive(summary.corpus.passing, "passing scripts"),
      total: positive(summary.corpus.scripts, "scripts"),
    },
  };
}

/** scripts/record_demo.sh writes the recording and the file that describes it. */
export function parseVideo(data: {
  version: string;
  seconds: number;
  chapters: Video["chapters"];
}): Video {
  const { version, seconds, chapters } = data;
  positive(seconds, "Length of the video");
  if (!version || chapters.length === 0)
    throw new Error("The video needs a version and chapters");
  for (const [index, { title, detail, time }] of chapters.entries()) {
    const previous = chapters[index - 1]?.time ?? -1;
    if (!title || !detail || time <= previous || time >= seconds)
      throw new Error(`Chapter ${index + 1} of the video is not valid`);
  }
  // The version in the address gives a new recording a new place in caches.
  const address = (type: string) => `/demos/kipferl-demo.${type}?v=${version}`;
  return {
    version,
    seconds,
    chapters,
    source: address("mp4"),
    poster: address("webp"),
  };
}

export function readVideo() {
  return parseVideo(json("public/demos/kipferl-demo.json"));
}

export function megabytes(bytes: number) {
  return `${(bytes / 1_000_000).toFixed(1)} MB`;
}
export function milliseconds(value: number) {
  return `${value < 10 ? value.toFixed(1) : value.toFixed(0)} ms`;
}
export function longDate(date: string) {
  return new Date(`${date}T00:00:00Z`).toLocaleDateString("en-GB", {
    day: "numeric",
    month: "long",
    year: "numeric",
    timeZone: "UTC",
  });
}
