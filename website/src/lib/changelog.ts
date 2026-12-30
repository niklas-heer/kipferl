import { readFileSync } from "node:fs";
import path from "node:path";
import type { Definition, List, ListItem, Nodes, Root } from "mdast";
import { remark } from "remark";
import remarkGfm from "remark-gfm";

// CHANGELOG.md in the repository root is the only source of this text. The page,
// the feed and llms-full.txt read it at build time, and any entry that breaks
// the rules below fails the build with the line to fix.

const repository = "https://github.com/niklas-heer/kipferl";

export type ChangeKind =
  | "added"
  | "changed"
  | "fixed"
  | "security"
  | "development";

const kinds: Record<string, ChangeKind> = {
  Added: "added",
  Changed: "changed",
  Deprecated: "changed",
  Removed: "changed",
  Performance: "changed",
  Compatibility: "changed",
  "Upgrade notes": "changed",
  Fixed: "fixed",
  Security: "security",
  Development: "development",
};

export type Change = { node: ListItem; breaking: boolean };
export type ChangeGroup = {
  title: string;
  kind: ChangeKind;
  changes: Change[];
};

/**
 * How much room a release gets on the page. Minor and major versions are
 * `feature` releases. A `small` release only has security updates, or says that
 * the CLI, runtime, and loader are unchanged.
 */
export type ReleaseWeight = "feature" | "standard" | "small";

export type Release = {
  /** `null` for changes on `main` that no release contains yet. */
  version: string | null;
  anchor: string;
  /** ISO date, `null` for unreleased changes. */
  date: string | null;
  weight: ReleaseWeight;
  intro: Root["children"];
  groups: ChangeGroup[];
  releaseUrl: string | null;
  compareUrl: string;
  /** The version that `compareUrl` starts from. */
  previous: string;
};

function fail(line: number | undefined, message: string): never {
  throw new Error(`CHANGELOG.md:${line ?? "?"}: ${message}`);
}

function lineOf(node: Nodes) {
  return node.position?.start.line;
}

function compareVersions(a: string, b: string) {
  const left = a.split(".").map(Number);
  const right = b.split(".").map(Number);
  const index = left.findIndex((part, i) => part !== right[i]);
  return index < 0 ? 0 : left[index] - right[index];
}

function isDate(value: string) {
  const date = new Date(`${value}T00:00:00Z`);
  return !Number.isNaN(date.getTime()) && date.toISOString().startsWith(value);
}

/** Links in the file are relative to the repository, so point them at GitHub. */
function resolveUrl(url: string, ref: string, line: number | undefined) {
  if (url.startsWith("#"))
    fail(line, `Link "${url}" needs a full URL, because the feed uses it too.`);
  const base = `${repository}/blob/${ref}/`;
  if (!URL.canParse(url, base)) fail(line, `Link "${url}" is not a valid URL.`);
  const resolved = new URL(url, base);
  if (!["https:", "http:", "mailto:"].includes(resolved.protocol))
    fail(line, `Link "${url}" must use https, http or mailto.`);
  return resolved.href;
}

/** Turns reference links into plain links and rejects what we cannot show. */
function prepare<T extends Nodes>(
  node: T,
  ref: string,
  definitions: Map<string, Definition>,
): T {
  if (
    node.type === "html" ||
    node.type === "image" ||
    node.type === "imageReference" ||
    node.type === "footnoteReference"
  )
    fail(
      lineOf(node),
      node.type === "html"
        ? `Raw HTML "${node.value}" would disappear. Put it in backticks.`
        : "Images and footnotes are not supported in changelog entries.",
    );
  if (node.type === "link")
    return {
      ...node,
      url: resolveUrl(node.url, ref, lineOf(node)),
      children: node.children.map((child) => prepare(child, ref, definitions)),
    };
  if (node.type === "linkReference") {
    const definition = definitions.get(node.identifier);
    if (!definition)
      fail(lineOf(node), `Link "[${node.identifier}]" has no URL.`);
    return {
      type: "link",
      url: resolveUrl(definition.url, ref, lineOf(definition)),
      children: node.children.map((child) => prepare(child, ref, definitions)),
    } as Nodes as T;
  }
  if (!("children" in node)) return node;
  const children = (node.children as Nodes[]).map((child) =>
    prepare(child, ref, definitions),
  );
  // A blank line between two entries must not change how a list looks. Only an
  // entry with several paragraphs of its own keeps them apart.
  if (node.type === "list")
    return { ...node, spread: false, children } as Nodes as T;
  if (node.type === "listItem") {
    const paragraphs = children.filter((child) => child.type === "paragraph");
    return { ...node, spread: paragraphs.length > 1, children } as Nodes as T;
  }
  return { ...node, children } as Nodes as T;
}

function isBreaking(item: ListItem) {
  const first = item.children[0];
  const lead = first?.type === "paragraph" ? first.children[0] : undefined;
  const text = lead?.type === "strong" ? lead.children[0] : undefined;
  return text?.type === "text" && /^breaking\b/i.test(text.value);
}

function weigh(
  version: string | null,
  groups: ChangeGroup[],
  source: string,
): ReleaseWeight {
  if (version?.endsWith(".0")) return "feature";
  const unchanged =
    /\bCLI,\s+runtime,\s+and\s+loader\s+are\s+(otherwise\s+)?unchanged\b/i;
  const visible = groups.some((group) =>
    ["added", "changed", "fixed"].includes(group.kind),
  );
  return visible && !unchanged.test(source) ? "standard" : "small";
}

export function parseChangelog(markdown: string): Release[] {
  const tree = remark().use(remarkGfm).parse(markdown);
  const sourceOf = (from: Nodes, to: Nodes = from) =>
    markdown.slice(from.position?.start.offset, to.position?.end.offset);
  const definitions = new Map<string, Definition>();
  const sections: Root["children"][] = [];
  for (const node of tree.children) {
    if (node.type === "definition") {
      definitions.set(node.identifier, node);
    } else if (node.type === "heading" && node.depth === 2) {
      sections.push([node]);
    } else {
      sections.at(-1)?.push(node);
    }
  }

  const releases: Release[] = [];
  let unreleased: Omit<Release, "compareUrl" | "previous"> | null = null;
  for (const [index, [heading, ...body]] of sections.entries()) {
    const line = lineOf(heading);
    const title = sourceOf(heading);
    const match = /^## \[(\d+\.\d+\.\d+)\] - (\d{4}-\d{2}-\d{2})$/.exec(title);
    const pending = title === "## [Unreleased]";
    if (!match && !pending)
      fail(
        line,
        `Expected "## [1.2.3] - 2026-01-31" or "## [Unreleased]", found "${title}".`,
      );
    if (pending && index > 0)
      fail(line, "[Unreleased] must be the first section.");
    const version = match?.[1] ?? null;
    const date = match?.[2] ?? null;
    const name = version ?? "Unreleased";
    if (date && !isDate(date)) fail(line, `"${date}" is not a real date.`);

    const ref = version ? `v${version}` : "main";
    const intro: Root["children"] = [];
    const groups: ChangeGroup[] = [];
    for (const node of body) {
      if (node.type === "heading") {
        const groupTitle = sourceOf(node).replace(/^#+\s+/, "");
        if (node.depth !== 3 || !Object.hasOwn(kinds, groupTitle))
          fail(
            lineOf(node),
            `Unknown change group "${groupTitle}" in ${name}. Use "### " and one of: ${Object.keys(kinds).join(", ")}.`,
          );
        if (groups.some((group) => group.title === groupTitle))
          fail(lineOf(node), `${name} has two "${groupTitle}" groups.`);
        groups.push({
          title: groupTitle,
          kind: kinds[groupTitle],
          changes: [],
        });
        continue;
      }
      const group = groups.at(-1);
      const prepared = prepare(node, ref, definitions);
      if (!group) {
        if (node.type !== "paragraph")
          fail(
            lineOf(node),
            `Entries in ${name} need a group heading such as "### Added".`,
          );
        intro.push(prepared);
        continue;
      }
      if (node.type !== "list")
        fail(
          lineOf(node),
          `"${group.title}" in ${name} must be a bullet list.`,
        );
      group.changes.push(
        ...(prepared as List).children.map((item) => {
          if (!item.children.length)
            fail(lineOf(item), `Empty entry in ${name}.`);
          return { node: item, breaking: isBreaking(item) };
        }),
      );
    }

    if (pending) {
      const filled = groups.filter((group) => group.changes.length);
      if (filled.length || intro.length)
        unreleased = {
          version,
          anchor: "unreleased",
          date,
          weight: "standard",
          intro,
          groups: filled,
          releaseUrl: null,
        };
      continue;
    }
    if (!version || !date) continue;
    if (!groups.length) fail(line, `${name} has no change groups.`);
    const empty = groups.find((group) => !group.changes.length);
    if (empty) fail(line, `"${empty.title}" in ${name} has no entries.`);

    const newer = releases.at(-1);
    if (newer?.version && newer.date) {
      if (compareVersions(newer.version, version) <= 0 || newer.date < date)
        fail(line, `${name} must be older than ${newer.version} above it.`);
      if (newer.previous !== version)
        fail(
          line,
          `The link for ${newer.version} compares with ${newer.previous}, but the release before it is ${version}.`,
        );
    }
    const definition = definitions.get(version);
    const compareUrl = definition?.url ?? "";
    const previous = compareUrl.startsWith(`${repository}/compare/v`)
      ? /\/compare\/v(\d+\.\d+\.\d+)\.\.\.v(\d+\.\d+\.\d+)$/.exec(compareUrl)
      : null;
    if (previous?.[2] !== version)
      fail(
        definition ? lineOf(definition) : line,
        `${name} needs a link at the end of the file: "[${version}]: ${repository}/compare/v<previous>...v${version}".`,
      );
    releases.push({
      version,
      anchor: `v${version}`,
      date,
      weight: weigh(version, groups, sourceOf(heading, body.at(-1))),
      intro,
      groups,
      releaseUrl: `${repository}/releases/tag/v${version}`,
      compareUrl,
      previous: previous[1],
    });
  }

  const latest = releases[0]?.version;
  if (!latest) fail(1, "No releases found.");
  return unreleased
    ? [
        {
          ...unreleased,
          previous: latest,
          compareUrl: `${repository}/compare/v${latest}...main`,
        },
        ...releases,
      ]
    : releases;
}

export function readChangelog() {
  return readFileSync(path.resolve(process.cwd(), "../CHANGELOG.md"), "utf8");
}

export function loadReleases() {
  return parseChangelog(readChangelog());
}
