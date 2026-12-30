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

function content({ intro, groups }: Release) {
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
    <content type="html">${escapeXml(content(release))}</content>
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
