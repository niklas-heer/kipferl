# Kipferl website

The documentation and landing site use Next.js, Fumadocs, and the repository's
pinned Node.js/Bun tools. Run these commands from the repository root after the
[mise setup](../README.md#development):

```bash
mise run website-dev
mise run website-check
```

Open [localhost:3000](http://localhost:3000) during development. `website-check`
installs dependencies from `website/bun.lock`, checks generated MDX/route types,
and builds the production site. Use Bun for dependency changes; do not add an
npm, pnpm, or Yarn lockfile.

## Try a script

The [bakery walkthrough](https://www.kipferl.dev/#try) shows how a short script becomes a standalone command. Pick a tray, flour or price calculation and change the order size. The browser simulates the output locally. It never evaluates Python or downloads an executable.

To check an example, copy the script to the filename shown in its tab. Run the two commands on the receipt, then run the executable from an empty directory. Compare both results with [the browser tests](tests/walkthrough.mjs). All nine combinations were checked with the published macOS ARM64 CLI for v0.9.4.

After `mise run website-check`, run these commands from `website/` and leave the server running.

```sh
mise exec -- bunx playwright install chromium webkit
mise exec -- bunx serve@14.2.5 out -l tcp://127.0.0.1:3000
```

In another terminal, run `mise exec -- bun run test:browser` from `website/`. To use another port, change it in the `serve` command and set `PORT` for the tests. The suite checks all nine examples, playback, keyboard controls, touch, search, accessibility and privacy signals. It simulates the production hosts using local files. After deployment, run `node tests/walkthrough.mjs --live` for the public UI checks. Both modes block real counts.

See [daily totals](counters/README.md) for the action relay, deployment order and rollback.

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
| `public/` | Images and demo recording |

The homepage recording is real terminal output from the published v0.9.0 CLI.
Install VHS, ttyd, FFmpeg (including ffprobe), WebP (`cwebp`), and the browser required by VHS,
then run from the repository root:

```bash
KIPFERL_DEMO_CLI=/absolute/path/to/published/kipferl mise run demo-gif
```

The default binary path is `target/published-stable-verification/kipferl-macos-aarch64`.
Use the published binary for your host: a local rebuild can have a different
runtime hash and will not inherit the release's tested package evidence.
The task checks version 0.9.0, runs `demo.tape` in a fresh temporary workspace,
and writes `public/demos/kipferl-0.9.0.mp4` and its lossless WebP poster at 1280×800.
It requires network access to PyPI for the real `tzdata==2025.2` download.
No output is mocked; any failed command invalidates the recording.

The three chapters create/run/test the generated starter, install and check the
reviewed package, then build `scripts/demo/zones.py` as a universal executable.
The recording copies that checked-in fixture into the project and displays it.
It validates the bundled UTC file's TZif header; this is not a demonstration of
timezone conversion APIs. Finally it deletes the temporary project and its
caches and runs the executable from a separate directory. Only that temporary
workspace is removed. Update the homepage's chapter seek times after re-recording
because actual download and execution times can vary. The poster is extracted
at second 29; override `KIPFERL_DEMO_POSTER_SECOND` if that view has shifted.
The root `demo.gif` and `public/demo.gif` are refreshed from this same recording,
so historical article embeds show the current branding. Their captions identify
the newer workflow rather than implying it was available in the older release.

Documentation covers stable v0.10.0 and the current `main` checkout. Clearly
label future source-only changes. The homepage, shared docs notice, and
AI-readable export read the stable version from `src/lib/release.ts`;
`scripts/check_docs_version.py` keeps it, the installation guide, and the
README aligned with the repository's `VERSION`.
Preserve the historical scope of release articles and performance measurements;
do not imply that rebuilding source updates the CLI's embedded release assets.
The public contributor guide lives in `content/docs/guides/development.mdx`.

The changelog page, its feed and `llms-full.txt` read the repository's
`CHANGELOG.md` at build time. Edit only that file. `src/lib/changelog.ts` checks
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

Deploy to Cloudflare Workers Static Assets (`www.kipferl.dev`, with `kipferl.dev`
redirecting to `https://www.kipferl.dev` via a Cloudflare zone 308 rule):

```bash
COUNTER_SERVICE=leitstand node config.mjs
npx --yes wrangler@4.173.1 deploy --config .wrangler/production.json --dry-run
npx --yes wrangler@4.173.1 deploy --config .wrangler/production.json
```
