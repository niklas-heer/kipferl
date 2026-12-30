import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { chromium, webkit } from "playwright";

const live = process.argv.includes("--live");
const origin = live
  ? "https://www.kipferl.dev"
  : `http://127.0.0.1:${process.env.PORT || "3000"}`;
const axe = createRequire(import.meta.url).resolve("axe-core/axe.min.js");
const errors = [];

async function open(browser, options, hash = "") {
  const context = await browser.newContext({
    reducedMotion: "reduce",
    ...options,
  });
  const page = await context.newPage();
  page.setDefaultTimeout(7500);
  page.on("pageerror", (error) => errors.push(error.message));
  await page.route("**/_events/**", (route) => route.abort());
  const response = await page.goto(`${origin}/changelog${hash}`);
  assert.equal(response.status(), 200);
  return page;
}

function visible(page, selector) {
  return page
    .locator(selector)
    .evaluateAll((nodes) => nodes.filter((node) => node.checkVisibility()));
}

async function kinds(page) {
  return page
    .locator("section [data-kind]")
    .evaluateAll((nodes) => [
      ...new Set(
        nodes
          .filter((node) => node.checkVisibility())
          .map((node) => node.dataset.kind),
      ),
    ]);
}

async function filter(browser, javaScriptEnabled) {
  const page = await open(browser, { javaScriptEnabled });
  const all = (await visible(page, "section[data-kinds]")).length;
  assert.ok(all > 10);
  await page.getByRole("radio", { name: "All" }).focus();
  for (const kind of ["added", "changed", "fixed", "security"]) {
    await page.keyboard.press("ArrowRight");
    assert.deepEqual(await kinds(page), [kind]);
    const shown = (await visible(page, "section[data-kinds]")).length;
    assert.ok(shown > 0 && shown < all, `${kind}: ${shown} of ${all}`);
    assert.equal(
      (await visible(page, "nav[aria-label=Versions] li")).length,
      shown,
    );
  }
  await page.getByRole("radio", { name: "All" }).check();
  assert.equal((await visible(page, "section[data-kinds]")).length, all);
  const more = page.locator('[id="v0.9.0"] summary').first();
  await more.focus();
  await page.keyboard.press("Enter");
  assert.ok(await page.locator('[id="v0.9.0"] details[open] li').count());
  await page.context().close();
}

async function layout(browser) {
  for (const colorScheme of ["light", "dark"]) {
    const page = await open(browser, { colorScheme }, "#v0.9.1");
    const top = await page
      .locator('[id="v0.9.1"] h2')
      .evaluate((node) => node.getBoundingClientRect().top);
    assert.ok(top > 110 && top < 320, `anchor lands at ${top}`);
    await page.addScriptTag({ path: axe });
    const violations = await page.evaluate(async () =>
      (await window.axe.run()).violations.map((v) => [
        v.id,
        v.nodes.map((n) => n.target),
      ]),
    );
    assert.deepEqual(violations, []);
    for (const details of await page.locator("section details").all())
      await details.evaluate((node) => {
        node.open = true;
      });
    for (const width of [320, 390, 700, 701, 768, 1000, 1001, 1440]) {
      await page.setViewportSize({ width, height: 900 });
      const overflow = await page.evaluate(
        () => document.documentElement.scrollWidth - innerWidth,
      );
      assert.ok(overflow <= 0, `${overflow}px wider than ${width}`);
    }
    await page.context().close();
  }
}

async function feed(browser) {
  const page = await open(browser, {});
  const href = await page
    .locator('link[rel=alternate][type="application/atom+xml"]')
    .getAttribute("href");
  assert.equal(new URL(href, origin).pathname, "/changelog.xml");
  const entries = await page.evaluate(async () => {
    const text = await (await fetch("/changelog.xml")).text();
    const xml = new DOMParser().parseFromString(text, "application/xml");
    if (xml.querySelector("parsererror")) return [];
    return [...xml.querySelectorAll("entry > link[rel=alternate]")].map(
      (link) => new URL(link.getAttribute("href")).hash.slice(1),
    );
  });
  const anchors = await page
    .locator("section[data-kinds]:not(#unreleased)")
    .evaluateAll((nodes) => nodes.map((node) => node.id));
  assert.deepEqual(entries, anchors);
  await page.context().close();
}

for (const engine of [chromium, webkit]) {
  const browser = await engine.launch();
  try {
    await filter(browser, true);
    await filter(browser, false);
    await layout(browser);
    if (engine === chromium) await feed(browser);
    assert.deepEqual(errors, []);
    console.log(engine.name(), "changelog passed");
  } finally {
    await browser.close();
  }
}
