import { readFileSync } from "node:fs";
import path from "node:path";
import type {
  Definition,
  List,
  ListItem,
  Nodes,
  Paragraph,
  PhrasingContent,
  Root,
  Strong,
} from "mdast";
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

/** The group with the short list at the top of a big release. */
const highlightsTitle = "Highlights";
const maxHighlights = 5;

/** A release with more entries than this is long and needs a summary. */
const longRelease = 12;

export type Change = {
  node: ListItem;
  breaking: boolean;
  /** Fragment of the entry on the page, made from its first words. */
  anchor: string;
  /** The "#### " heading that the entry is under. */
  topic: string | null;
};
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
  /** More entries than a reader can scan, so the page folds them. */
  long: boolean;
  intro: Root["children"];
  /** At most five entries that sum up a big release. */
  highlights: ListItem[];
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

function textOf(node: Nodes): string {
  if ("value" in node) return node.value;
  return "children" in node ? node.children.map(textOf).join("") : "";
}

/** The bold sentence "Breaking: ..." that starts an entry, if there is one. */
function breakingLead(item: ListItem): Strong | null {
  const first = item.children[0];
  const lead = first?.type === "paragraph" ? first.children[0] : undefined;
  return lead?.type === "strong" && /^breaking\b/i.test(textOf(lead))
    ? lead
    : null;
}

/**
 * Splits a breaking change into its title, without the word "Breaking", and the
 * explanation after it.
 */
export function splitBreaking(item: ListItem): {
  title: PhrasingContent[];
  body: ListItem["children"];
} {
  const lead = breakingLead(item);
  if (!lead) throw new Error("splitBreaking needs a breaking change.");
  const [first, ...title] = lead.children;
  if (first.type === "text") {
    const value = first.value.replace(/^breaking:?\s*/i, "");
    if (value)
      title.unshift({
        ...first,
        value: value[0].toUpperCase() + value.slice(1),
      });
  }
  const [paragraph, ...blocks] = item.children as [
    Paragraph,
    ...ListItem["children"],
  ];
  const rest = paragraph.children.slice(1);
  if (rest[0]?.type === "text")
    rest[0] = { ...rest[0], value: rest[0].value.trimStart() };
  const hasText = rest.some((node) => textOf(node));
  return {
    title,
    body: hasText ? [{ ...paragraph, children: rest }, ...blocks] : blocks,
  };
}

/** A readable fragment that stays the same when entries change their order. */
function entryAnchor(release: string, item: ListItem, used: Set<string>) {
  const words = textOf(breakingLead(item) ?? item.children[0])
    .replace(/^breaking:?\s*/i, "")
    .toLowerCase()
    .split(/[^a-z0-9]+/)
    .filter(Boolean)
    .slice(0, 8)
    .join("-");
  const base = `${release}-${words || "entry"}`;
  let anchor = base;
  for (let copy = 2; used.has(anchor); copy++) anchor = `${base}-${copy}`;
  used.add(anchor);
  return anchor;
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
    const anchor = version ? `v${version}` : "unreleased";
    const intro: Root["children"] = [];
    const highlights: ListItem[] = [];
    const groups: ChangeGroup[] = [];
    // The page uses these fragments itself.
    const anchors = new Set([`${anchor}-title`, `${anchor}-breaking`]);
    let summary: Nodes | null = null;
    let topic: { title: string; node: Nodes; used: boolean } | null = null;
    const closeTopic = () => {
      if (topic && !topic.used)
        fail(lineOf(topic.node), `"${topic.title}" in ${name} has no entries.`);
      topic = null;
    };
    for (const node of body) {
      if (node.type === "heading") {
        const groupTitle = sourceOf(node).replace(/^#+\s+/, "");
        closeTopic();
        const current = groups.at(-1);
        if (node.depth === 4 && current) {
          if (current.changes.some((change) => change.topic === groupTitle))
            fail(
              lineOf(node),
              `"${current.title}" in ${name} has two "${groupTitle}" headings.`,
            );
          topic = { title: groupTitle, node, used: false };
          continue;
        }
        if (node.depth === 3 && groupTitle === highlightsTitle) {
          if (summary || groups.length)
            fail(
              lineOf(node),
              `"${highlightsTitle}" in ${name} must be the first group, and only once.`,
            );
          if (intro.length !== 1)
            fail(
              lineOf(node),
              `"${highlightsTitle}" in ${name} needs one paragraph of one or two sentences above it.`,
            );
          summary = node;
          continue;
        }
        if (node.depth !== 3 || !Object.hasOwn(kinds, groupTitle))
          fail(
            lineOf(node),
            `Unknown change group "${groupTitle}" in ${name}. Use "### " and one of: ${[highlightsTitle, ...Object.keys(kinds)].join(", ")}.`,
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
      if (!group && summary) {
        if (node.type !== "list")
          fail(
            lineOf(node),
            `"${highlightsTitle}" in ${name} must be a bullet list.`,
          );
        for (const item of (prepared as List).children) {
          if (
            item.children.length !== 1 ||
            item.children[0].type !== "paragraph"
          )
            fail(
              lineOf(item),
              `A highlight in ${name} must be one short paragraph.`,
            );
          if (breakingLead(item))
            fail(
              lineOf(item),
              `A breaking change in ${name} belongs in a group such as "### Changed", where the page counts it.`,
            );
          highlights.push(item);
        }
        if (highlights.length > maxHighlights)
          fail(
            lineOf(node),
            `${name} has ${highlights.length} highlights. Keep at most ${maxHighlights}.`,
          );
        continue;
      }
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
          const lead = breakingLead(item);
          if (lead && !/^breaking: .*\.$/is.test(textOf(lead)))
            fail(
              lineOf(item),
              `A breaking change in ${name} must start with a full bold sentence: "**Breaking: what changed.** What to do."`,
            );
          return {
            node: item,
            breaking: Boolean(lead),
            anchor: entryAnchor(anchor, item, anchors),
            topic: topic?.title ?? null,
          };
        }),
      );
      if (topic) topic.used = true;
    }
    closeTopic();
    if (summary && !highlights.length)
      fail(lineOf(summary), `"${highlightsTitle}" in ${name} has no entries.`);
    const total = groups.reduce((sum, group) => sum + group.changes.length, 0);
    const long = total > longRelease;

    if (pending) {
      const filled = groups.filter((group) => group.changes.length);
      if (filled.length || intro.length)
        unreleased = {
          version,
          anchor,
          date,
          weight: "standard",
          long,
          intro,
          highlights,
          groups: filled,
          releaseUrl: null,
        };
      continue;
    }
    if (!version || !date) continue;
    if (!groups.length) fail(line, `${name} has no change groups.`);
    const empty = groups.find((group) => !group.changes.length);
    if (empty) fail(line, `"${empty.title}" in ${name} has no entries.`);
    if (long && !summary)
      fail(
        line,
        `${name} has ${total} entries. Start it with one or two sentences and "### ${highlightsTitle}" with at most ${maxHighlights} entries.`,
      );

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
      anchor,
      date,
      weight: weigh(version, groups, sourceOf(heading, body.at(-1))),
      long,
      intro,
      highlights,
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
