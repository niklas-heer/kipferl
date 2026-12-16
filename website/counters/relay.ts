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
const receiver = "https://kipferl-counts.niklas-heer.workers.dev";

function actionFor(url: URL) {
  const action = /^\/_events\/([a-z]+)$/.exec(url.pathname)?.[1];
  return !url.search && action && actions.has(action) ? action : null;
}

function empty(request: Request) {
  return !request.body || request.headers.get("content-length") === "0";
}

const reply = (status = 204) => new Response(null, { status });

// Vercel has no Cloudflare service bindings. Construct a fresh request here
// so the visitor's headers, address, cookies and body never reach the Worker.
export async function relay(request: Request, send = fetch) {
  const url = new URL(request.url);
  const action = actionFor(url);
  if (!action) return reply(404);
  if (request.method !== "POST") return reply(405);
  const h = request.headers;
  // Next.js can construct the request URL from an internal server address.
  // Match the browser's Origin to the public HTTPS host, never a forwarded URL.
  const origin = h.has("host") ? `https://${h.get("host")}` : url.origin;
  if (
    !origins.has(origin) ||
    h.get("origin") !== origin ||
    (origins.has(url.origin) && url.origin !== origin)
  )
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
    // A proxy can omit Content-Length and still supply an empty stream.
    if (h.has("content-length") && h.get("content-length") !== "0")
      return reply(400);
    if (request.body) {
      const reader = request.body.getReader();
      if (!(await reader.read()).done) {
        void reader.cancel().catch(() => {});
        return reply(400);
      }
    }
    const response = await send(`${receiver}/_events/${action}`, {
      method: "POST",
      headers: { "X-Kipferl-Event": "1" },
      redirect: "error",
      signal: AbortSignal.timeout(2500),
    });
    return reply(response.status === 204 ? 204 : 503);
  } catch {
    return reply(503);
  }
}

type Bindings = {
  EVENT_LIMIT: { limit(input: { key: string }): Promise<{ success: boolean }> };
  COUNTERS: { record(action: string): Promise<boolean> };
};

// This write-only endpoint has no CORS grants. The custom header prevents
// third-party browser forms from incrementing counts. It is not a secret.
export default {
  async fetch(request: Request, env: Bindings) {
    const url = new URL(request.url);
    const action = actionFor(url);
    if (url.origin !== receiver || !action) return reply(404);
    if (request.method !== "POST") return reply(405);
    const h = request.headers;
    if (
      h.get("x-kipferl-event") !== "1" ||
      h.has("origin") ||
      h.get("dnt") === "1" ||
      h.get("sec-gpc") === "1" ||
      !empty(request)
    )
      return reply();
    try {
      if (request.body && (await request.arrayBuffer()).byteLength)
        return reply();
      const { success } = await env.EVENT_LIMIT.limit({ key: action });
      if (!success || (await env.COUNTERS.record(action))) return reply();
    } catch {
      return reply(503);
    }
    return reply(503);
  },
};
