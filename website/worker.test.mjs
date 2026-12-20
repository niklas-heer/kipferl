import { test } from "bun:test";
import assert from "node:assert/strict";
import worker from "./worker.mjs";

const origin = "https://www.kipferl.dev";
const actions = ["view", "edit", "run", "build", "install", "github", "video"];

function post(path, headers = {}, body = undefined, host = origin) {
  return new Request(`${host}${path}`, {
    method: "POST",
    headers: {
      origin,
      "sec-fetch-site": "same-origin",
      "x-site-event": "1",
      ...headers,
    },
    body,
  });
}

test("records every approved action through the private KipferlMetrics binding", async () => {
  const recorded = [];
  for (const action of actions) {
    const response = await worker.fetch(post(`/_events/${action}`), {
      EVENT_LIMIT: { limit: async ({ key }) => ({ success: key === action }) },
      COUNTERS: { record: async (name) => Boolean(recorded.push(name)) },
    });
    assert.equal(response.status, 204);
  }
  assert.deepEqual(recorded, actions);
});

test("enforces origin, headers, privacy opt-outs, empty body and rate limit", async () => {
  let writes = 0;
  const env = {
    EVENT_LIMIT: { limit: async () => ({ success: true }) },
    COUNTERS: {
      record: async () => {
        writes++;
        return true;
      },
    },
  };
  const emptyStream = new ReadableStream({
    start(c) {
      c.close();
    },
  });
  assert.equal(
    (await worker.fetch(post("/_events/run", {}, emptyStream), env)).status,
    204,
  );
  assert.equal(writes, 1);

  assert.equal((await worker.fetch(post("/_events/unknown"), env)).status, 404);
  assert.equal(
    (await worker.fetch(post("/_events/view?a=1"), env)).status,
    404,
  );
  assert.equal(
    (await worker.fetch(new Request(`${origin}/_events/view`), env)).status,
    405,
  );
  assert.equal(
    (
      await worker.fetch(
        post("/_events/view", {}, undefined, "https://preview.example"),
        env,
      )
    ).status,
    403,
  );
  assert.equal(
    (
      await worker.fetch(
        post("/_events/view", { origin: "https://evil.example" }),
        env,
      )
    ).status,
    403,
  );
  assert.equal(
    (
      await worker.fetch(
        post("/_events/view", { "sec-fetch-site": "cross-site" }),
        env,
      )
    ).status,
    400,
  );
  assert.equal(
    (await worker.fetch(post("/_events/view", { "x-site-event": "" }), env))
      .status,
    400,
  );
  assert.equal(
    (await worker.fetch(post("/_events/view", {}, "body"), env)).status,
    400,
  );

  for (const skipped of [
    post("/_events/view", { dnt: "1" }),
    post("/_events/view", { "sec-gpc": "1" }),
    post("/_events/view", { "user-agent": "HeadlessChrome" }),
  ]) {
    assert.equal((await worker.fetch(skipped, env)).status, 204);
  }
  assert.equal(writes, 1);

  assert.equal(
    (
      await worker.fetch(post("/_events/view"), {
        EVENT_LIMIT: { limit: async () => ({ success: false }) },
        COUNTERS: {
          record: async () => {
            writes++;
            return true;
          },
        },
      })
    ).status,
    204,
  );
  assert.equal(writes, 1);

  assert.equal(
    (
      await worker.fetch(post("/_events/build"), {
        EVENT_LIMIT: { limit: async () => ({ success: true }) },
        COUNTERS: { record: async () => false },
      })
    ).status,
    503,
  );
});
