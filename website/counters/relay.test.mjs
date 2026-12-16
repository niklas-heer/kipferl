import { expect, test } from "bun:test";
import worker, { relay } from "./relay.ts";

const origin = "https://www.kipferl.dev";
const receiver = "https://kipferl-counts.niklas-heer.workers.dev";
function event(path, headers = {}, body, host = origin) {
  return new Request(host + path, {
    method: "POST",
    headers: {
      origin,
      "sec-fetch-site": "same-origin",
      "x-site-event": "1",
      cookie: "private=example",
      "x-forwarded-for": "192.0.2.1",
      ...headers,
    },
    body,
  });
}

test("only fixed action names cross the relay and reach the private binding", async () => {
  const recorded = [];
  const actions = [
    "view",
    "edit",
    "run",
    "build",
    "install",
    "github",
    "video",
  ];
  for (const action of actions) {
    const path = `/_events/${action}`;
    const response = await relay(event(path), (url, init) => {
      expect(url).toBe(receiver + path);
      expect(init.headers).toEqual({ "X-Kipferl-Event": "1" });
      expect(init.body).toBeUndefined();
      expect(init.redirect).toBe("error");
      return worker.fetch(new Request(url, init), {
        EVENT_LIMIT: {
          limit: async ({ key }) => ({ success: key === action }),
        },
        COUNTERS: { record: async (name) => Boolean(recorded.push(name)) },
      });
    });
    expect(response.status).toBe(204);
  }
  expect(recorded).toEqual(actions);
});

test("match the public host behind Next.js and check empty streams", async () => {
  let sent = 0;
  const send = async () => {
    sent++;
    return new Response(null, { status: 204 });
  };
  const host = "www.kipferl.dev";
  const request = (headers, body) =>
    event("/_events/view", headers, body, "http://localhost:3000");
  const stream = new ReadableStream({
    start(controller) {
      controller.close();
    },
  });
  expect((await relay(request({ host }, stream), send)).status).toBe(204);
  expect(sent).toBe(1);
  for (const invalid of [
    request({ "x-forwarded-host": host }),
    request({ host: "preview.example" }),
    request({ host, origin: "https://kipferl.dev" }),
    request({ host }, "text"),
    event("/_events/view", { host: "preview.example" }),
  ]) {
    expect((await relay(invalid, send)).status).toBeGreaterThanOrEqual(400);
  }
  expect(sent).toBe(1);
});

test("ignore previews, cross-site requests, opt-outs, bots, unknown names and inputs", async () => {
  let sent = 0;
  const path = "/_events/view";
  for (const request of [
    event(path, { origin: "https://kipferl.dev" }),
    event(path, { "sec-fetch-site": "cross-site" }),
    event(path, { "x-site-event": "" }),
    event(path, { dnt: "1" }),
    event(path, { "sec-gpc": "1" }),
    event(path, { "user-agent": "HeadlessChrome" }),
    event(path, {}, "text"),
    event(path, { "content-length": "0" }, "text"),
    event(
      path,
      { origin: "https://preview.example" },
      undefined,
      "https://preview.example",
    ),
    event("/_events/other"),
    event(`${path}?value=private`),
    new Request(origin + path),
  ])
    await relay(request, () => {
      sent++;
    });
  expect(sent).toBe(0);
});

test("the public Worker rejects direct browser calls and enforces the limit", async () => {
  const url = `${receiver}/_events/edit`;
  const headers = { "x-kipferl-event": "1" };
  let limited = 0;
  let writes = 0;
  const env = {
    EVENT_LIMIT: { limit: async () => ({ success: ++limited > 1 }) },
    COUNTERS: {
      record: async () => {
        writes++;
        return false;
      },
    },
  };
  for (const request of [
    new Request(url),
    new Request(url, { method: "POST" }),
    new Request(url, { method: "POST", headers: { ...headers, origin } }),
    new Request(url, { method: "POST", headers, body: "text" }),
    new Request(`${url}?query`, { method: "POST", headers }),
  ])
    await worker.fetch(request, env);
  expect(limited).toBe(0);
  const send = () =>
    worker.fetch(new Request(url, { method: "POST", headers }), env);
  expect((await send()).status).toBe(204);
  expect(writes).toBe(0);
  expect((await send()).status).toBe(503);
  expect(writes).toBe(1);
  const failed = await relay(event("/_events/view"), async () => {
    throw Error("offline");
  });
  expect(failed.status).toBe(503);
});
