# Kipferl website

The documentation and landing site use Next.js, Fumadocs, and the repository's
pinned Node.js/Bun tools. Run these commands from the repository root after the
[mise setup](../README.md#development):

```bash
mise run website-dev
mise run website-check
```

Open [localhost:3000](http://localhost:3000) during development. `website-check`
installs dependencies from `website/bun.lock`, runs lint and the unit tests,
checks generated MDX/route types, and builds the production site. Use Bun for dependency changes; do not add an
npm, pnpm, or Yarn lockfile.

## Homepage

The homepage has no facts typed by hand. It reads them from files while the site
is built, in `src/lib/home-data.ts`:

| What the page shows | File |
| --- | --- |
| Scripts, commands and their output, size of the app | `src/examples/*.py` and `src/examples/recorded.json` |
| Results of "Try a script" | `src/examples/bakery.json` |
| Tests against CPython | `../conformance/status.json` |
| Start times | `../benchmarks/startup_cpython.json` |
| Version, length and chapters of the video | `public/demos/kipferl-demo.json` |

After a release, or after a change to a script in `src/examples/`, record the
output again with the published Linux program:

```bash
python3 website/src/examples/record.py /absolute/path/to/kipferl-linux-x86_64
```

It runs every command in a temporary folder and downloads nothing. A unit test
fails if a script changed after the last recording. `benchmarks/README.md`
explains how to measure the start times.

[Try a script](https://www.kipferl.dev/#try) is a simulation. The visitor picks a
script and an order size, and the page shows what Kipferl printed for exactly
that script. The browser runs no Python and downloads no program.

The picture at the top is `public/hero/`. It is transparent, so the light and the
dark theme use the same file. Phones get another composition, `kipferl-small-*`.
`src/app/(home)/opengraph-hero.png` is the same art for link previews.

## Browser tests

After `mise run website-check`, run these commands from `website/` and leave the
server running:

```sh
mise exec -- bunx playwright install chromium webkit
mise exec -- bunx serve@14.2.5 out -l tcp://127.0.0.1:3000
```

In another terminal, run `mise exec -- bun run test:browser` from `website/`. To
use another port, change it in the `serve` command and set `PORT` for the tests.
`node tests/walkthrough.mjs --only=chromium` runs the homepage tests in one
browser. They check the picture and the install command on a phone and a laptop,
all nine bakery examples, the video, keyboard controls, touch, search,
accessibility and privacy signals. They simulate the production hosts using
local files. After deployment, run `node tests/walkthrough.mjs --live` for the
public UI checks. Both modes block real counts.

WebKit needs libraries that some Linux systems do not have. There, run the tests
in the Playwright container from the repository root:

```sh
podman run --rm --ipc=host --userns=keep-id --network=host -v "$PWD:/work" \
  -w /work/website -e HOME=/tmp mcr.microsoft.com/playwright:v1.63.0-noble \
  node tests/walkthrough.mjs
```

## Website files

| Location | Purpose |
| --- | --- |
| `content/docs/` | MDX documentation; `meta.json` defines navigation |
| `src/app/(home)/page.tsx` | Landing page |
| `src/app/blog/` | Dated release stories and engineering articles |
| `src/app/(home)/changelog/` | Changelog page, built from `../CHANGELOG.md` |
| `src/app/changelog.xml/route.ts` | Atom feed with one entry per release |
| `src/app/docs/[[...slug]]/page.tsx` | Shared documentation rendering and source-version notice |
| `src/lib/source.ts` | Content loading and machine-readable documentation |
| `src/app/api/search/route.ts` | Search index |
| `src/app/llms-full.txt/route.ts` | Complete documentation text |
| `src/examples/` | Scripts of the homepage and their recorded output |
| `public/` | Images and the video |
| `worker.mjs` | Cloudflare Worker that counts visits, see [Daily totals](#daily-totals) |

## Video

The video on the homepage is a real recording. Record it from the repository
root with a published Linux program:

```bash
mise run demo-gif /absolute/path/to/kipferl-linux-x86_64
```

It needs Podman or Docker, and Python 3. The commands of `demo.tape` run in a
container without network and without Python. The task stops if one of them
fails. It writes `kipferl-demo.mp4`, `kipferl-demo.webp` and `kipferl-demo.json`
to `public/demos/`. The titles of the chapters come from the `# Chapter:` lines
in `demo.tape`, and their times are found in the finished video. When a video
gets another name, add its old address to `public/_redirects`.

`public/demo.gif` belongs to the article about version 0.6. Leave it as it is.

## Documentation and changelog

Documentation covers stable v0.10.0 and the current `main` checkout. Clearly
label future source-only changes. The homepage, shared docs notice, and
AI-readable export read the stable version from `src/lib/release.ts`;
`scripts/check_docs_version.py` keeps it, the installation guide, and the
README aligned with the repository's `VERSION`.
Preserve the historical scope of release articles and performance measurements;
do not imply that rebuilding source updates the CLI's embedded release assets.
The public contributor guide lives in `content/docs/guides/development.mdx`.

The changelog page, its feed and `llms-full.txt` read the repository's
`CHANGELOG.md` at build time. Edit only that file. The entry of a big release
starts with a summary: one or two sentences and a "### Highlights" list. Long
groups may have `####` sub-headings. `src/lib/changelog.ts` checks the summary,
the version headings, dates, group names and comparison links, and the build
stops with the line number when an entry does not parse. Minor and major
versions get the most room on the page. A release looks small when it only has
security updates, or when its text says "The CLI, runtime, and loader are
unchanged". `tests/changelog.mjs` checks the page and runs with `test:browser`.

Recipe blocks in `content/docs/guides/recipes.mdx` mirror `examples/recipes/`.
From the repository root, run:

```bash
mise exec -- python3 scripts/check_recipes.py --docs-only
mise run recipes
```

The first checks snippet drift. The second also runs the examples and packaged
binaries with local fixtures. Keep internal links consistent with navigation;
new guide pages are automatically included in search, page metadata, and the
machine-readable docs.
The compatibility guide reads `verified-packages.json` and
`support-priorities.json` under `../compatibility/packages/` at build time,
validating scope/platform evidence before displaying working-package badges.
Its expanded source audit reads `popularity-audit.json`. Keep the repository's
`compatibility/` directory available when building the site; do not copy rows into MDX or public assets. The adapter
validates coverage metadata and maps only display fields into the interactive
search/filter table. Regenerate the canonical audit before rebuilding to publish
new results. JSON, CSV, and Markdown evidence links point to the repository.
The site displays the canonical macOS ARM64 screen. Release CLIs embed the
independently generated report for their own platform; the release attaches
those reports and their checksums. Keep that distinction explicit rather than
presenting one platform's result as evidence for all targets.

Run the website checks directly from `website/` when working on its components:

```bash
mise exec -- bun run lint
mise exec -- bun run test
mise exec -- bun run types:check
mise exec -- bun run build
```

## Deploy

The site runs on Cloudflare Workers Static Assets as `www.kipferl.dev`. A
Cloudflare rule redirects `kipferl.dev` there with status 308. Build the site,
then run from `website/`:

```bash
COUNTER_SERVICE=leitstand node config.mjs
npx --yes wrangler@4.173.1 deploy --config .wrangler/production.json --dry-run
npx --yes wrangler@4.173.1 deploy --config .wrangler/production.json
```

`COUNTER_SERVICE` is the name of the private Worker that keeps the totals. Deploy
that one first, because `config.mjs` binds the website to it. Use a Wrangler
login for the account that owns both.

## Daily totals

`src/lib/site-counts.ts` sends an empty request to `/_events/<action>` for each
counted action, at most once per page load. The actions are view, edit, run,
build, install, github and video. It sends nothing if the browser asks not to be
tracked.

`worker.mjs` answers these requests. It checks the origin, the privacy signals of
the browser and the fixed list of actions, limits the rate of each action, and
passes only the name of the action to the `KipferlMetrics` entry point of the
private Worker. It can't read the totals. Every other address is a static file
and never reaches the Worker.

Anyone can imitate the request outside a browser, so read the totals as
estimates. The page works the same if the counter is down. `bun run test` covers
the Worker with a fake counter.

To go back to an earlier version, use `wrangler rollback --name kipferl` for the website and
leave the private Worker as it is.
