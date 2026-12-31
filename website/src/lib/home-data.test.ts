// @ts-expect-error Bun supplies test types at runtime.
import { expect, test } from "bun:test";
import {
  longDate,
  megabytes,
  milliseconds,
  parseVideo,
  readCompatibility,
  readStartTimes,
  readVideo,
} from "./home-data";

test("the numbers of the homepage come from files that exist", () => {
  const { behaviours, scripts, targets } = readCompatibility();
  expect(behaviours.passing).toBeGreaterThan(behaviours.failing);
  expect(scripts.passing).toBeLessThanOrEqual(scripts.total);
  expect(targets.length).toBeGreaterThan(0);
  const times = readStartTimes();
  expect(times.programs.length).toBeGreaterThan(0);
  expect(times.programs.every(({ starts }) => starts >= 100)).toBe(true);
});

test("the video describes itself", () => {
  const video = readVideo();
  expect(video.source).toBe(`/demos/kipferl-demo.mp4?v=${video.version}`);
  const chapter = { title: "Build", detail: "One file", time: 3 };
  const base = { version: "1.0.0", seconds: 10 };
  expect(() => parseVideo({ ...base, chapters: [] })).toThrow("chapters");
  expect(() => parseVideo({ ...base, chapters: [chapter, chapter] })).toThrow(
    "Chapter 2",
  );
  expect(() =>
    parseVideo({ ...base, chapters: [{ ...chapter, time: 10 }] }),
  ).toThrow("Chapter 1");
});

test("values read well", () => {
  expect(megabytes(2_831_879)).toBe("2.8 MB");
  expect(milliseconds(1.94)).toBe("1.9 ms");
  expect(milliseconds(21.4)).toBe("21 ms");
  expect(longDate("2026-12-31")).toBe("31 December 2026");
});
