import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { chromium, webkit } from "playwright";

const live = process.argv.includes("--live");
const production = "https://www.kipferl.dev";
const local = `http://127.0.0.1:${process.env.PORT || "3000"}`;
const axe = createRequire(import.meta.url).resolve("axe-core/axe.min.js");
const errors = [];
const orders = [8, 24, 50];
const cases = {
  trays: ["Baking trays: 1", "Baking trays: 2", "Baking trays: 5"],
  flour: ["Flour: 200 g", "Flour: 600 g", "Flour: 1250 g"],
  price: ["Total: 14.00 EUR", "Total: 42.00 EUR", "Total: 87.50 EUR"],
};
function button(page, name) {
  return page.getByRole("button", { name, exact: true });
}

async function open(browser, options, mode) {
  const page = await browser.newPage({ reducedMotion: "reduce", ...options });
  page.setDefaultTimeout(7500);
  page.on("pageerror", (e) => errors.push(e.message));
  // Never send counts, even if a future regression enables them in automation.
  await page.route("**/*", async (route) => {
    const url = new URL(route.request().url());
    if (url.pathname.startsWith("/_events/")) {
      errors.push("unexpected event request");
      return route.abort();
    }
    if (mode) {
      // Only local files are served to these simulated production origins.
      const response = await route.fetch({
        url: local + url.pathname + url.search,
        maxRedirects: 0,
      });
      return route.fulfill({ response });
    }
    return route.continue();
  });
  if (mode) {
    await page.addInitScript((privacy) => {
      if (privacy === "hidden")
        Object.defineProperty(document, "visibilityState", {
          value: "hidden",
          configurable: true,
        });
      Object.defineProperties(navigator, {
        webdriver: { value: privacy === "automated" },
        doNotTrack: { value: privacy === "dnt" ? "1" : null },
        globalPrivacyControl: { value: privacy === "gpc" },
        clipboard: { value: { writeText: async () => {} } },
      });
      const fetch = window.fetch;
      window.counts = [];
      window.fetch = (input, init) => {
        if (typeof input === "string" && input.startsWith("/_events/")) {
          window.counts.push([input, init]);
          return Promise.reject(Error("Counter unavailable"));
        }
        return fetch(input, init);
      };
      document.addEventListener(
        "click",
        (event) => {
          if (event.target.closest('a[href^="https://github.com/"]'))
            event.preventDefault();
        },
        true,
      );
    }, mode);
  }
  const origin =
    mode === "apex"
      ? "https://kipferl.dev"
      : mode === "preview"
        ? "https://preview.example"
        : mode || live
          ? production
          : local;
  const response = await page.goto(`${origin}/#try`);
  assert.equal(response.status(), 200);
  await page.evaluate(() => document.fonts.ready);
  // The text is there before the buttons work. On the public site, the script
  // that makes them work can arrive some seconds later.
  await page.waitForFunction(() => {
    const button = document.querySelector("#try button");
    return Object.keys(button ?? {}).some((key) => key.startsWith("__react"));
  });
  return page;
}

async function accessibility(page) {
  await page.addScriptTag({ path: axe });
  const violations = await page.evaluate(async () =>
    (await window.axe.run()).violations.map((v) => [
      v.id,
      v.nodes.map((n) => n.target),
    ]),
  );
  assert.deepEqual(violations, []);
}

async function desktop(browser) {
  const page = await open(browser, {
    viewport: { width: 1440, height: 900 },
    permissions: ["clipboard-write", "clipboard-read"],
  });
  assert.equal(
    await page.locator("link[rel=canonical]").evaluate((link) => link.href),
    `${production}/`,
  );
  assert.ok(await page.locator('a[href="https://nheer.io/?v=1"]').count());
  const panel = page.locator("#try");
  // The visitor knows that this is a simulation before the first click.
  await panel.getByText("This is a simulation").waitFor();
  for (const [file, results] of Object.entries(cases)) {
    await button(page, `${file}.py`).focus();
    await page.keyboard.press("Enter");
    for (const [index, order] of orders.entries()) {
      await button(page, String(order)).focus();
      await page.keyboard.press("Space");
      await button(page, "Run script").focus();
      await page.keyboard.press("Enter");
      const output = panel.locator("output");
      assert.equal(await output.locator("strong").innerText(), results[index]);
      await page.keyboard.press("Enter");
      await button(page, "Start over").waitFor();
      assert.deepEqual(await output.locator("strong").allTextContents(), [
        results[index],
        results[index],
      ]);
      assert.deepEqual(await output.locator("code").allTextContents(), [
        `$ kipferl run ${file}.py`,
        `$ kipferl build ${file}.py -o ${file}`,
        `$ ./${file}`,
      ]);
      if (!live) {
        await button(page, "Copy script").click();
        await button(page, "Copied").waitFor();
        assert.equal(
          await page.evaluate(() => navigator.clipboard.readText()),
          await panel.locator("pre code").textContent(),
        );
      }
    }
  }
  await accessibility(page);
  for (const width of [
    320, 360, 390, 430, 700, 701, 800, 801, 1024, 1440, 1920,
  ]) {
    await page.setViewportSize({ width, height: 900 });
    const overflow = await page.evaluate(() => {
      // Code may be wider than the screen if it scrolls inside its window.
      const scrolls = (el) =>
        el &&
        (getComputedStyle(el).overflowX === "auto" ||
          scrolls(el.parentElement));
      return [...document.querySelectorAll("body, main *")]
        .filter(
          (el) =>
            el.clientWidth > 1 &&
            el.scrollWidth > el.clientWidth + 1 &&
            !scrolls(el),
        )
        .map((el) => el.className);
    });
    assert.deepEqual(overflow, [], String(width));
  }
  await button(page, "Start over").click();
  assert.equal(await panel.locator("output strong").count(), 0);
  await page.getByRole("button", { name: /^Play the video/ }).click();
  await page.waitForFunction(
    () => document.querySelector("#demo video").currentTime > 0.1,
  );
  await page.locator("#demo ol button").nth(1).click();
  await page.waitForFunction(() => {
    const [, second] = document.querySelectorAll("#demo ol button");
    const [minutes, seconds] = second.innerText.split("\n")[0].split(":");
    const time = document.querySelector("#demo video").currentTime;
    return second.ariaCurrent === "step" && time >= +minutes * 60 + +seconds;
  });
  for (const [name, start] of [
    ["Copy filetypes.py", "import argparse"],
    ["Copy three commands", "kipferl check filetypes.py\nkipferl build"],
  ]) {
    await button(page, name).click();
    const copied = await page.evaluate(() => navigator.clipboard.readText());
    assert.ok(copied.startsWith(start), copied);
  }
  await page.close();
}

// The install command and the picture are both there without scrolling. The
// picture is loaded once, in the right shape, and nothing moves while it loads.
async function hero(browser) {
  for (const [width, height, shape] of [
    [390, 844, "kipferl-small-"],
    [1280, 800, "kipferl-"],
  ]) {
    for (const colorScheme of ["light", "dark"]) {
      const page = await browser.newPage({
        viewport: { width, height },
        colorScheme,
      });
      const pictures = [];
      page.on("request", (request) => {
        const { pathname } = new URL(request.url());
        if (pathname.startsWith("/hero/")) pictures.push(pathname);
      });
      await page.addInitScript(() => {
        window.shift = 0;
        new PerformanceObserver((list) => {
          for (const entry of list.getEntries()) window.shift += entry.value;
        }).observe({ type: "layout-shift", buffered: true });
      });
      await page.goto(live ? production : local, { waitUntil: "networkidle" });
      const copy = await button(page, "Copy install command").boundingBox();
      const picture = await page.locator("picture img").boundingBox();
      assert.ok(copy.y + copy.height < height, "the command is visible");
      assert.ok(picture.y + picture.height < height, "the picture is visible");
      assert.equal(pictures.length, 1, pictures.join());
      assert.match(pictures[0], new RegExp(`^/hero/${shape}\\d+\\.avif$`));
      const shift = await page.evaluate(() => window.shift);
      assert.ok(shift < 0.01, `the page moved by ${shift}`);
      await accessibility(page);
      await page.close();
    }
  }
}

async function phone(browser) {
  const page = await open(browser, {
    viewport: { width: 390, height: 844 },
    hasTouch: true,
    isMobile: true,
    colorScheme: "dark",
  });
  await button(page, "price.py").tap();
  await button(page, "50").tap();
  await button(page, "Run script").tap();
  await button(page, "Build & run").tap();
  await button(page, "Start over").waitFor();
  assert.equal(
    await page.locator("#try output strong").last().innerText(),
    "Total: 87.50 EUR",
  );
  if (browser.browserType() === chromium) await accessibility(page);
  await button(page, "Open Search").tap();
  const search = page.getByRole("dialog");
  await search.locator("input").fill("universal");
  await search
    .getByText("Build standalone apps", { exact: true })
    .first()
    .waitFor();
  await page.close();
}

async function privacy(browser) {
  for (const mode of [
    "normal",
    "apex",
    "preview",
    "gpc",
    "dnt",
    "automated",
    "hidden",
  ]) {
    const page = await open(browser, {}, mode);
    if (mode === "hidden") {
      await button(page, "price.py").click();
      await button(page, "Run script").click();
      await button(page, "Build & run").waitFor();
      assert.deepEqual(await page.evaluate(() => window.counts), []);
      await page.evaluate(() => {
        delete document.visibilityState;
        document.dispatchEvent(new Event("visibilitychange"));
      });
    }
    await button(page, "8").click();
    await button(page, "Run script").click();
    await button(page, "Build & run").click();
    await button(page, "Start over").click();
    await button(page, "Run script").click();
    await button(page, "Copy install command").click();
    await button(page, "Install command copied").waitFor();
    await page.locator("footer a").filter({ hasText: "GitHub" }).click();
    await page.locator("video").dispatchEvent("play");
    const counts = await page.evaluate(() => window.counts);
    const actions = ["normal", "apex", "hidden"].includes(mode)
      ? ["view", "edit", "run", "build", "install", "github", "video"]
      : [];
    assert.deepEqual(
      counts,
      actions.map((action) => [
        `/_events/${action}`,
        {
          method: "POST",
          headers: { "X-Site-Event": "1" },
          credentials: "omit",
          referrerPolicy: "no-referrer",
          redirect: "error",
          keepalive: true,
        },
      ]),
      mode,
    );
    // Next.js may still prefetch pages through the simulated origin.
    await page.unrouteAll({ behavior: "ignoreErrors" });
    await page.close();
  }
}

// For example: node tests/walkthrough.mjs --only=chromium
const only = process.argv
  .find((option) => option.startsWith("--only="))
  ?.slice(7);
for (const engine of [chromium, webkit]) {
  if (only && engine.name() !== only) continue;
  const browser = await engine.launch();
  try {
    if (engine === chromium) {
      await Promise.all([
        desktop(browser),
        hero(browser),
        phone(browser),
        live || privacy(browser),
      ]);
    } else {
      await phone(browser);
    }
    assert.deepEqual(errors, []);
    console.log(engine.name(), live ? "live" : "local", "passed");
  } finally {
    await browser.close();
  }
}
