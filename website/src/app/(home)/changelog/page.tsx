import type { Element, Nodes as HastNodes } from "hast";
import { toJsxRuntime } from "hast-util-to-jsx-runtime";
import { ArrowUpRight, ChevronDown, Rss } from "lucide-react";
import { toHast } from "mdast-util-to-hast";
import type { Metadata } from "next";
import Link from "next/link";
import { Fragment, jsx, jsxs } from "react/jsx-runtime";
import {
  type Change,
  type ChangeGroup,
  type ChangeKind,
  loadReleases,
  type Release,
} from "@/lib/changelog";
import styles from "./changelog.module.css";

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

// Long groups start with this many entries. The rest is one click away.
const visibleChanges = 5;

const dateFormat = new Intl.DateTimeFormat("en", {
  dateStyle: "medium",
  timeZone: "UTC",
});

function ReleaseDate({ date }: { date: string }) {
  return <time dateTime={date}>{dateFormat.format(new Date(date))}</time>;
}

function render(tree: HastNodes) {
  return toJsxRuntime(tree, { Fragment, jsx, jsxs });
}

function ChangeText({ change }: { change: Change }) {
  // Render a list with one entry, then keep only what is inside its <li>.
  const list = toHast({
    type: "list",
    spread: false,
    children: [change.node],
  }) as Element;
  const item = list.children.find((child) => child.type === "element");
  return render({ type: "root", children: item?.children ?? [] });
}

function Changes({ changes }: { changes: Change[] }) {
  return (
    <ul className={styles.changes}>
      {changes.map((change) => (
        <li
          key={change.node.position?.start.offset}
          className={change.breaking ? styles.breaking : undefined}
        >
          <ChangeText change={change} />
        </li>
      ))}
    </ul>
  );
}

function Group({ group }: { group: ChangeGroup }) {
  // Breaking changes come first, so they never hide behind "Show more".
  const changes = [
    ...group.changes.filter((change) => change.breaking),
    ...group.changes.filter((change) => !change.breaking),
  ];
  const limit =
    group.kind === "development"
      ? 0
      : changes.length > visibleChanges + 1
        ? visibleChanges
        : changes.length;
  const rest = changes.slice(limit);
  return (
    <div className={styles.group} data-kind={group.kind}>
      <h3>
        <span className={styles.tag}>{group.title}</span>
        {changes.length > 1 && (
          <span className={styles.count}>
            {changes.length}
            <span className="sr-only"> entries</span>
          </span>
        )}
      </h3>
      <div>
        {limit > 0 && <Changes changes={changes.slice(0, limit)} />}
        {rest.length > 0 && (
          <details className={styles.more}>
            <summary>
              <ChevronDown size={15} aria-hidden="true" />
              <span className={styles.whenClosed}>
                Show {rest.length}
                {limit > 0 && " more"}
                <span className="sr-only">
                  {" "}
                  {group.title.toLowerCase()} entries
                </span>
              </span>
              <span className={styles.whenOpen}>Show fewer</span>
            </summary>
            <Changes changes={rest} />
          </details>
        )}
      </div>
    </div>
  );
}

function kindsOf(release: Release) {
  return [...new Set(release.groups.map((group) => group.kind))].join(" ");
}

function ReleaseSection({ release }: { release: Release }) {
  const { anchor, compareUrl, date, groups, intro, previous, releaseUrl } =
    release;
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
        {groups.map((group) => (
          <Group key={group.title} group={group} />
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
