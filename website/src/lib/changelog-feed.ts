import { toHtml } from "hast-util-to-html";
import { toHast } from "mdast-util-to-hast";
import type { Release } from "./changelog";

const site = "https://www.kipferl.dev";

function escapeXml(value: string) {
  return value
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

/** What the feed says about a big release. The page has the rest. */
function summary({ version, intro, highlights, groups }: Release, url: string) {
  const changes = groups.flatMap((group) => group.changes);
  const breaking = changes.filter((change) => change.breaking).length;
  const warning = breaking ? ` ${breaking} of them can break a script.` : "";
  return toHtml(
    toHast({
      type: "root",
      children: [
        ...intro,
        { type: "list", spread: false, children: highlights },
        {
          type: "paragraph",
          children: [
            {
              type: "link",
              url,
              children: [
                {
                  type: "text",
                  value: `Read all ${changes.length} changes in Kipferl ${version}`,
                },
              ],
            },
            { type: "text", value: `.${warning}` },
          ],
        },
      ],
    }),
  );
}

function content(release: Release, url: string) {
  if (release.highlights.length) return summary(release, url);
  const { intro, groups } = release;
  return toHtml(
    toHast({
      type: "root",
      children: [
        ...intro,
        ...groups.flatMap(({ title, changes }) => [
          {
            type: "heading" as const,
            depth: 3 as const,
            children: [{ type: "text" as const, value: title }],
          },
          {
            type: "list" as const,
            spread: false,
            children: changes.map((change) => change.node),
          },
        ]),
      ],
    }),
  );
}

/** An Atom feed with one entry per release. Unreleased changes stay out. */
export function renderChangelogFeed(releases: Release[]) {
  const published = releases.filter((release) => release.version);
  const entries = published.map((release) => {
    const url = `${site}/changelog#${release.anchor}`;
    return `  <entry>
    <title>Kipferl ${release.version}</title>
    <id>${url}</id>
    <link rel="alternate" type="text/html" href="${url}"/>
    <link rel="related" type="text/html" href="${release.releaseUrl}"/>
    <published>${release.date}T00:00:00Z</published>
    <updated>${release.date}T00:00:00Z</updated>
    <content type="html">${escapeXml(content(release, url))}</content>
  </entry>`;
  });
  return `<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom" xml:lang="en">
  <title>Kipferl changelog</title>
  <subtitle>What changed in each Kipferl release.</subtitle>
  <id>${site}/changelog</id>
  <link rel="alternate" type="text/html" href="${site}/changelog"/>
  <link rel="self" type="application/atom+xml" href="${site}/changelog.xml"/>
  <icon>${site}/favicon.svg</icon>
  <updated>${published[0]?.date}T00:00:00Z</updated>
  <author><name>Kipferl</name><uri>${site}</uri></author>
${entries.join("\n")}
</feed>
`;
}
