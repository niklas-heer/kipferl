import type { Element, Nodes as HastNodes } from "hast";
import { toJsxRuntime } from "hast-util-to-jsx-runtime";
import { ArrowUpRight, ChevronRight, Rss } from "lucide-react";
import type { ListItem } from "mdast";
import { toHast } from "mdast-util-to-hast";
import type { Metadata } from "next";
import Link from "next/link";
import type { ReactNode } from "react";
import { Fragment, jsx, jsxs } from "react/jsx-runtime";
import {
  type Change,
  type ChangeGroup,
  type ChangeKind,
  loadReleases,
  type Release,
  splitBreaking,
} from "@/lib/changelog";
import styles from "./changelog.module.css";
import { OpenTarget } from "./open-target";

const description =
  "What changed in each Kipferl release: new features, changes, fixes and security updates, newest first.";

export const metadata: Metadata = {
  title: { absolute: "Changelog | Kipferl" },
  description,
  alternates: {
    canonical: "https://www.kipferl.dev/changelog",
    types: {
      "application/atom+xml": [
        { url: "/changelog.xml", title: "Kipferl changelog" },
      ],
    },
  },
  openGraph: {
    title: "Kipferl changelog",
    description,
    type: "website",
    url: "https://www.kipferl.dev/changelog",
  },
};

const filters: { kind: "all" | ChangeKind; label: string }[] = [
  { kind: "all", label: "All" },
  { kind: "added", label: "Added" },
  { kind: "changed", label: "Changed" },
  { kind: "fixed", label: "Fixed" },
  { kind: "security", label: "Security" },
];

// The file has the groups with breaking changes first. Here those changes have
// a place of their own, so new features come first.
const groupOrder = ["Security", "Added", "Performance"];
const kindOrder: ChangeKind[] = ["changed", "fixed", "development"];

function position({ title, kind }: ChangeGroup) {
  const index = groupOrder.indexOf(title);
  return index < 0 ? groupOrder.length + kindOrder.indexOf(kind) : index;
}

const dateFormat = new Intl.DateTimeFormat("en", {
  dateStyle: "medium",
  timeZone: "UTC",
});

function ReleaseDate({ date }: { date: string }) {
  return <time dateTime={date}>{dateFormat.format(new Date(date))}</time>;
}

/** A browser may break a line inside `--all`. Short code stays whole. */
function Code({ children }: { children?: ReactNode }) {
  const isShort = typeof children === "string" && children.length < 25;
  return (
    <code className={isShort ? "whitespace-nowrap" : undefined}>
      {children}
    </code>
  );
}

function render(tree: HastNodes) {
  return toJsxRuntime(tree, {
    Fragment,
    jsx,
    jsxs,
    components: { code: Code },
  });
}

function ItemText({ item }: { item: ListItem }) {
  // Render a list with one entry, then keep only what is inside its <li>.
  const list = toHast({
    type: "list",
    spread: false,
    children: [item],
  }) as Element;
  const content = list.children.find((child) => child.type === "element");
  return render({ type: "root", children: content?.children ?? [] });
}

function Changes({ changes }: { changes: Change[] }) {
  return (
    <ul className={styles.changes}>
      {changes.map(({ anchor, node }) => (
        <li key={anchor} id={anchor}>
          <a className={styles.permalink} href={`#${anchor}`}>
            <span className="sr-only">Link to this entry</span>
          </a>
          <ItemText item={node} />
        </li>
      ))}
    </ul>
  );
}

/** The entries of a group, under their sub-headings if it has some. */
function Topics({ changes }: { changes: Change[] }) {
  const topics = [...new Set(changes.map((change) => change.topic))];
  if (topics.length < 2) return <Changes changes={changes} />;
  return topics.map((topic) => (
    <div key={topic} className={styles.topic}>
      {topic && <h4>{topic}</h4>}
      <Changes changes={changes.filter((change) => change.topic === topic)} />
    </div>
  ));
}

function Count({
  value,
  noun,
}: {
  value: number;
  noun: [one: string, many: string];
}) {
  return (
    <span className={styles.count}>
      {value}
      <span className="sr-only"> {noun[value === 1 ? 0 : 1]}</span>
    </span>
  );
}

function BreakingChange({ change, open }: { change: Change; open: boolean }) {
  const { title, body } = splitBreaking(change.node);
  const heading = render(toHast({ type: "paragraph", children: title }));
  if (!body.length)
    return (
      <div id={change.anchor} className={styles.breakingTitle}>
        {heading}
      </div>
    );
  return (
    <details open={open}>
      <summary className={styles.breakingTitle}>
        <ChevronRight size={16} aria-hidden="true" />
        {heading}
      </summary>
      {/* The fragment is inside, because browsers open what is around it. */}
      <div id={change.anchor} className={styles.breakingBody}>
        <ItemText item={{ ...change.node, children: body }} />
        <a className={styles.breakingLink} href={`#${change.anchor}`}>
          Link to this change
        </a>
      </div>
    </details>
  );
}

function BreakingChanges({ release }: { release: Release }) {
  const changes = release.groups.flatMap((group) =>
    group.changes
      .filter((change) => change.breaking)
      .map((change) => ({ change, kind: group.kind })),
  );
  if (!changes.length) return null;
  // What a script runs into every day comes before the special cases.
  changes.sort(
    (a, b) => Number(a.kind === "security") - Number(b.kind === "security"),
  );
  const kinds = [...new Set(changes.map(({ kind }) => kind))].join(" ");
  return (
    <div
      id={`${release.anchor}-breaking`}
      className={styles.breaking}
      data-kinds={kinds}
    >
      <h3>
        What can break your script{" "}
        <Count
          value={changes.length}
          noun={["breaking change", "breaking changes"]}
        />
      </h3>
      <ul>
        {changes.map(({ change, kind }) => (
          <li key={change.anchor} data-kind={kind}>
            <BreakingChange change={change} open={!release.long} />
          </li>
        ))}
      </ul>
    </div>
  );
}

function Group({ group, release }: { group: ChangeGroup; release: Release }) {
  const changes = group.changes.filter((change) => !change.breaking);
  const breaking = group.changes.length - changes.length;
  const title = (
    <h3>
      <span className={styles.tag}>{group.title}</span>
      {changes.length > 0 && (
        <Count value={changes.length} noun={["entry", "entries"]} />
      )}
    </h3>
  );
  const more = breaking > 0 && (
    <p className={styles.above}>
      <a href={`#${release.anchor}-breaking`}>
        {breaking} {changes.length > 0 && "more "}
        {breaking === 1 ? "is" : "are"} under “What can break your script”
      </a>
    </p>
  );
  const folds =
    group.kind === "development" ||
    (group.kind !== "security" && release.weight !== "small");
  if (!folds || !changes.length)
    return (
      <div className={styles.group} data-kind={group.kind}>
        {title}
        <div>
          {changes.length > 0 && <Topics changes={changes} />}
          {more}
        </div>
      </div>
    );
  return (
    <details
      className={styles.group}
      data-kind={group.kind}
      open={!release.long && group.kind !== "development"}
    >
      <summary>
        <ChevronRight size={16} aria-hidden="true" />
        {title}
      </summary>
      <div className={styles.folded}>
        <Topics changes={changes} />
        {more}
      </div>
    </details>
  );
}

function kindsOf(release: Release) {
  return [...new Set(release.groups.map((group) => group.kind))].join(" ");
}

function ReleaseSection({ release }: { release: Release }) {
  const { anchor, compareUrl, date, highlights, intro, previous, releaseUrl } =
    release;
  const groups = release.groups.toSorted((a, b) => position(a) - position(b));
  const name = release.version ?? "Unreleased";
  return (
    <section
      id={anchor}
      className={styles.release}
      data-kinds={kindsOf(release)}
      data-weight={release.weight}
      aria-labelledby={`${anchor}-title`}
    >
      <header className={styles.releaseHeader}>
        <h2 id={`${anchor}-title`}>
          <a href={`#${anchor}`}>{name}</a>
        </h2>
        <p className={styles.date}>
          {date ? <ReleaseDate date={date} /> : "On main, not released yet"}
        </p>
        <p className={styles.releaseLinks}>
          {releaseUrl && (
            <a href={releaseUrl}>
              Release<span className="sr-only"> {name} on GitHub</span>
              <ArrowUpRight size={13} aria-hidden="true" />
            </a>
          )}
          <a href={compareUrl}>
            Compare<span className="sr-only"> {name} with</span> {previous}
            <ArrowUpRight size={13} aria-hidden="true" />
          </a>
        </p>
      </header>
      <div className={styles.releaseBody}>
        {intro.length > 0 && (
          <div className={styles.intro}>
            {render(toHast({ type: "root", children: intro }))}
          </div>
        )}
        {highlights.length > 0 && (
          <>
            <h3 className="sr-only">Highlights</h3>
            <ul className={styles.highlights}>
              {highlights.map((item) => (
                <li key={item.position?.start.offset}>
                  <ItemText item={item} />
                </li>
              ))}
            </ul>
          </>
        )}
        <BreakingChanges release={release} />
        {groups.map((group) => (
          <Group key={group.title} group={group} release={release} />
        ))}
      </div>
    </section>
  );
}

export default function ChangelogPage() {
  const releases = loadReleases();
  const latest = releases.find((release) => release.version);
  const feature = releases.find((release) => release.weight === "feature");
  return (
    <div className={styles.page}>
      <OpenTarget />
      <div className={styles.shell}>
        <header className={styles.hero}>
          <div>
            <h1>Changelog</h1>
            <p>
              What changed in each Kipferl release, newest first.{" "}
              <Link href="/docs/getting-started/installation">
                Install or upgrade
              </Link>
            </p>
          </div>
          <dl>
            {latest?.date && (
              <div>
                <dt>Latest release</dt>
                <dd>
                  <a href={`#${latest.anchor}`}>{latest.version}</a>
                  <ReleaseDate date={latest.date} />
                </dd>
              </div>
            )}
            {feature?.date && feature !== latest && (
              <div>
                <dt>Latest feature release</dt>
                <dd>
                  <a href={`#${feature.anchor}`}>{feature.version}</a>
                  <ReleaseDate date={feature.date} />
                </dd>
              </div>
            )}
          </dl>
        </header>

        <div className={styles.toolbar}>
          <fieldset>
            <legend className="sr-only">Show releases with</legend>
            {filters.map(({ kind, label }) => (
              <label key={kind} data-kind={kind}>
                <input
                  type="radio"
                  name="kind"
                  value={kind}
                  defaultChecked={kind === "all"}
                />
                {label}
              </label>
            ))}
          </fieldset>
          <a className={styles.feed} href="/changelog.xml">
            <Rss size={15} aria-hidden="true" />
            Feed<span className="sr-only"> of releases (Atom)</span>
          </a>
        </div>

        <div className={styles.columns}>
          <nav className={styles.versions} aria-label="Versions">
            <ol>
              {releases.map((release) => (
                <li
                  key={release.anchor}
                  data-kinds={kindsOf(release)}
                  data-weight={release.weight}
                >
                  <a href={`#${release.anchor}`}>
                    {release.version ?? "Unreleased"}
                  </a>
                </li>
              ))}
            </ol>
          </nav>
          <div>
            {releases.map((release) => (
              <ReleaseSection key={release.anchor} release={release} />
            ))}
          </div>
        </div>
      </div>
    </div>
  );
}
