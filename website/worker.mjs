// Only /_events/* runs this Worker. Static pages, docs, search index and
// demo assets are served directly as Cloudflare Workers Static Assets.
const origins = new Set(["https://www.kipferl.dev", "https://kipferl.dev"]);
const actions = new Set([
  "view",
  "edit",
  "run",
  "build",
  "install",
  "github",
  "video",
]);
const reply = (status = 204) => new Response(null, { status });

function actionFor(url) {
  const action = /^\/_events\/([a-z]+)$/.exec(url.pathname)?.[1];
  return !url.search && action && actions.has(action) ? action : null;
}

async function empty(request) {
  const size = request.headers.get("content-length");
  if (size !== null && size !== "0") return false;
  if (!request.body) return true;
  const reader = request.body.getReader();
  if ((await reader.read()).done) return true;
  void reader.cancel().catch(() => {});
  return false;
}

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    const action = actionFor(url);
    if (!action) return reply(404);
    if (request.method !== "POST") return reply(405);
    const h = request.headers;
    if (!origins.has(url.origin) || h.get("origin") !== url.origin)
      return reply(403);
    if (
      h.get("sec-fetch-site") !== "same-origin" ||
      h.get("x-site-event") !== "1"
    )
      return reply(400);
    if (
      h.get("dnt") === "1" ||
      h.get("sec-gpc") === "1" ||
      /bot|crawler|spider|headless/i.test(h.get("user-agent") ?? "")
    )
      return reply();
    try {
      if (!(await empty(request))) return reply(400);
      const { success } = await env.EVENT_LIMIT.limit({ key: action });
      if (!success || (await env.COUNTERS.record(action))) return reply();
    } catch {
      return reply(503);
    }
    return reply(503);
  },
};
