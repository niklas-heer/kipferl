import assert from "node:assert/strict";
import { test } from "node:test";
import { loadReleases, parseChangelog, splitBreaking } from "./changelog";
import { renderChangelogFeed } from "./changelog-feed";
import { stableVersion } from "./release";

const compare = "https://github.com/niklas-heer/kipferl/compare";

const fixture = `# Changelog

Introduction.

## [Unreleased]

## [1.1.1] - 2026-03-02

### Security

- Update a parser. The CLI, runtime,
  and loader are unchanged from 1.1.0.

## [1.1.0] - 2026-03-01

Rebuild your apps.

### Added

- Read \`a < b && c\` from [the guide](docs/guide.md) & more.

- See [the notes][notes].

### Changed

- Small change.
- **BREAKING: overflow raises.** Details:
  - one
  - two

### Development

- Faster checks.

[1.1.0]: ${compare}/v1.0.0...v1.1.0
[1.1.1]: ${compare}/v1.1.0...v1.1.1
[notes]: https://example.com/notes
`;

function rejects(from: string, to: string, message: RegExp) {
  assert.ok(fixture.includes(from), from);
  assert.throws(() => parseChangelog(fixture.replace(from, to)), message);
}

test("reads versions, dates, groups and links, newest first", () => {
  const [patch, minor, ...rest] = parseChangelog(fixture);
  assert.equal(rest.length, 0);
  assert.deepEqual(
    [patch.version, patch.anchor, patch.date, patch.previous],
    ["1.1.1", "v1.1.1", "2026-03-02", "1.1.0"],
  );
  assert.equal(
    patch.releaseUrl,
    "https://github.com/niklas-heer/kipferl/releases/tag/v1.1.1",
  );
  assert.equal(patch.compareUrl, `${compare}/v1.1.0...v1.1.1`);
  assert.equal(minor.intro.length, 1);
  assert.deepEqual(
    minor.groups.map(({ title, kind, changes }) => [
      title,
      kind,
      changes.length,
    ]),
    [
      ["Added", "added", 2],
      ["Changed", "changed", 2],
      ["Development", "development", 1],
    ],
  );
  assert.deepEqual(
    minor.groups[1].changes.map((change) => change.breaking),
    [false, true],
  );
});

test("gives feature releases more weight than maintenance releases", () => {
  const weights = (markdown: string) =>
    parseChangelog(markdown).map((release) => release.weight);
  assert.deepEqual(weights(fixture), ["small", "feature"]);
  // A new feature on the website does not change the tool.
  assert.deepEqual(weights(fixture.replace("### Security", "### Added")), [
    "small",
    "feature",
  ]);
  assert.deepEqual(
    weights(
      fixture
        .replace("### Security", "### Fixed")
        .replace("are unchanged from", "differ from"),
    ),
    ["standard", "feature"],
  );
});

test("shows unreleased changes only when there are some", () => {
  const heading = "## [Unreleased]\n";
  assert.equal(
    parseChangelog(fixture.replace(heading, `${heading}\n### Added\n`))[0]
      .version,
    "1.1.1",
  );
  const [unreleased] = parseChangelog(
    fixture.replace(heading, `${heading}\n### Added\n\n- Soon.\n`),
  );
  assert.equal(unreleased.version, null);
  assert.equal(unreleased.anchor, "unreleased");
  assert.equal(unreleased.releaseUrl, null);
  assert.equal(unreleased.compareUrl, `${compare}/v1.1.1...main`);
});

test("names the line and the problem when an entry does not parse", () => {
  rejects(
    "## [1.1.1] - 2026-03-02",
    "## 1.1.1 (2026-03-02)",
    /CHANGELOG\.md:7: Expected/,
  );
  rejects("2026-03-02", "2026-02-30", /:7: "2026-02-30" is not a real date/);
  rejects("2026-03-02", "2026-02-01", /1\.1\.0 must be older than 1\.1\.1/);
  rejects(
    "### Security",
    "### Secruity",
    /:9: Unknown change group "Secruity"/,
  );
  rejects("### Changed", "### Added", /1\.1\.0 has two "Added" groups/);
  rejects("- Faster checks.", "", /"Development" in 1\.1\.0 has no entries/);
  rejects("- Faster checks.", "Faster checks.", /must be a bullet list/);
  rejects("Rebuild your apps.", "- Rebuild.", /need a group heading/);
  rejects("Small change.", "Modules print as <module>.", /Raw HTML "<module>"/);
  rejects("docs/guide.md", "javascript:alert(1)", /must use https/);
  rejects("[1.1.1]: ", "[1.1.2]: ", /:7: 1\.1\.1 needs a link/);
  rejects("v1.1.0...v1.1.1", "v1.0.0...v1.1.1", /release before it is 1\.1\.0/);
  assert.throws(() => parseChangelog("# Changelog\n"), /No releases found/);
});

test("the repository changelog parses and starts with the stable version", () => {
  const releases = loadReleases().filter((release) => release.version);
  assert.equal(releases[0].version, stableVersion);
  assert.equal(
    new Set(releases.map((release) => release.anchor)).size,
    releases.length,
  );
});

test("the feed has one escaped entry per release and no unreleased changes", () => {
  const feed = renderChangelogFeed(
    parseChangelog(
      fixture.replace(
        "## [Unreleased]\n",
        "## [Unreleased]\n\n### Added\n\n- Soon.\n",
      ),
    ),
  );
  assert.deepEqual(
    [...feed.matchAll(/<id>(.*?)<\/id>/g)].map((match) => match[1]),
    [
      "https://www.kipferl.dev/changelog",
      "https://www.kipferl.dev/changelog#v1.1.1",
      "https://www.kipferl.dev/changelog#v1.1.0",
    ],
  );
  assert.ok(!feed.includes("Soon."));
  assert.match(feed, /<updated>2026-03-02T00:00:00Z<\/updated>\n {2}<author>/);
  const entry = feed.slice(feed.lastIndexOf('<content type="html">'));
  const html = entry
    .slice(entry.indexOf(">") + 1, entry.indexOf("</content>"))
    .replaceAll("&lt;", "<")
    .replaceAll("&gt;", ">")
    .replaceAll("&quot;", '"')
    .replaceAll("&amp;", "&");
  assert.ok(html.startsWith("<p>Rebuild your apps.</p>\n<h3>Added</h3>"), html);
  assert.ok(html.includes("<code>a &#x3C; b &#x26;&#x26; c</code>"), html);
  // Relative links point at the file as it was in that release.
  assert.ok(
    html.includes(
      'href="https://github.com/niklas-heer/kipferl/blob/v1.1.0/docs/guide.md"',
    ),
    html,
  );
  assert.ok(html.includes('<a href="https://example.com/notes">'), html);
});

const summary = `Rebuild your apps.

### Highlights

- **Faster start** of \`apps\`.
- See [the list](docs/list.md).
`;
const big = fixture
  .replace("Rebuild your apps.\n", summary)
  .replace(
    "- Faster checks.",
    Array.from({ length: 12 }, (_, i) => `- Check ${i}.`).join("\n"),
  );

function rejectsBig(from: string, to: string, message: RegExp) {
  assert.ok(big.includes(from), from);
  assert.throws(() => parseChangelog(big.replace(from, to)), message);
}

test("reads the summary of a big release", () => {
  const [patch, minor] = parseChangelog(big);
  assert.deepEqual([patch.long, patch.highlights.length], [false, 0]);
  assert.deepEqual([minor.long, minor.highlights.length], [true, 2]);
  assert.deepEqual(
    minor.groups.map((group) => group.title),
    ["Added", "Changed", "Development"],
  );
});

test("stops at a wrong or missing summary", () => {
  const highlights = summary.slice(summary.indexOf("### Highlights"));
  rejectsBig(highlights, "", /:14: 1\.1\.0 has 16 entries\. Start it with/);
  rejectsBig("Rebuild your apps.\n", "", /needs one paragraph/);
  rejectsBig(
    "Rebuild your apps.\n",
    "One.\n\nTwo.\n",
    /:20: "Highlights" in 1\.1\.0 needs one paragraph/,
  );
  rejectsBig(
    "- **Faster start** of `apps`.",
    "- One.\n- Two.\n- Three.\n- Four.\n- Five.",
    /1\.1\.0 has 6 highlights\. Keep at most 5/,
  );
  rejectsBig("- **Faster start**", "**Faster start**", /must be a bullet list/);
  rejectsBig("of `apps`.", "of apps.\n\n  More.", /one short paragraph/);
  rejectsBig("**Faster start**", "**Breaking: start.**", /belongs in a group/);
  rejectsBig(highlights, "### Highlights\n", /"Highlights" .* has no entries/);
  rejectsBig(
    "### Development",
    "### Highlights\n\n- Late.\n\n### Development",
    /must be the first group/,
  );
});

test("reads sub-headings and stops at empty or repeated ones", () => {
  const topics = (markdown: string) =>
    parseChangelog(markdown)[1].groups[1].changes.map(({ topic }) => topic);
  const from = "- Small change.\n";
  const to = "#### Commands\n\n- Small change.\n\n#### Modules\n\n";
  assert.deepEqual(topics(fixture), [null, null]);
  assert.deepEqual(topics(fixture.replace(from, to)), ["Commands", "Modules"]);
  rejects(
    from,
    `${from}\n#### A\n\n#### B\n\n`,
    /"A" in 1\.1\.0 has no entries/,
  );
  rejects("### Development", "#### A\n\n### Development", /"A" .* no entries/);
  rejects(from, to.replace("Modules", "Commands"), /has two "Commands"/);
});

test("splits a breaking change into its title and what to do", () => {
  const changes = (markdown: string) => parseChangelog(markdown)[1].groups[1];
  const { title, body } = splitBreaking(changes(fixture).changes[1].node);
  assert.deepEqual(
    title.map((node) => "value" in node && node.value),
    ["Overflow raises."],
  );
  assert.deepEqual(
    body.map((node) => node.type),
    ["paragraph", "list"],
  );
  const code = splitBreaking(
    changes(
      fixture.replace(
        "**BREAKING: overflow raises.** Details:",
        "**Breaking: `re` changed.**",
      ),
    ).changes[1].node,
  );
  assert.equal(code.title[0].type, "inlineCode");
  assert.deepEqual(
    code.body.map((node) => node.type),
    ["list"],
  );
  rejects("overflow raises.**", "overflow raises**,", /full bold sentence/);
  rejects("BREAKING: overflow", "Breaking overflow", /full bold sentence/);
});

test("gives each entry a fragment from its words", () => {
  const anchors = (markdown: string) =>
    parseChangelog(markdown)[1].groups[1].changes.map(({ anchor }) => anchor);
  assert.deepEqual(anchors(fixture), [
    "v1.1.0-small-change",
    "v1.1.0-overflow-raises",
  ]);
  assert.deepEqual(
    anchors(fixture.replace("- Small", "- Small change!\n- Small")),
    ["v1.1.0-small-change", "v1.1.0-small-change-2", "v1.1.0-overflow-raises"],
  );
});

test("the feed has the summary of a big release and a link to the rest", () => {
  const feed = renderChangelogFeed(parseChangelog(big));
  const entry = feed.slice(feed.lastIndexOf('<content type="html">'));
  assert.match(entry, /Rebuild your apps\.[\s\S]*Faster start/);
  assert.match(
    entry,
    /changelog#v1\.1\.0&quot;&gt;Read all 16 changes in Kipferl 1\.1\.0&lt;\/a&gt;\. 1 of them can break a script\./,
  );
  assert.ok(!entry.includes("Check 1."));
  assert.ok(feed.includes("Update a parser."));
});
