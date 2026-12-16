import { mkdirSync, writeFileSync } from "node:fs";

const service = process.env.COUNTER_SERVICE;
if (!service || !/^[a-z0-9-]+$/.test(service))
  throw Error("Set COUNTER_SERVICE to the private counter Worker name");
const config = {
  name: "kipferl-counts",
  main: "../relay.ts",
  compatibility_date: "2026-12-01",
  workers_dev: true,
  preview_urls: false,
  services: [{ binding: "COUNTERS", service, entrypoint: "KipferlMetrics" }],
  ratelimits: [
    {
      name: "EVENT_LIMIT",
      namespace_id: "16122062",
      simple: { limit: 120, period: 60 },
    },
  ],
};
const directory = new URL("./.wrangler/", import.meta.url);
mkdirSync(directory, { recursive: true });
writeFileSync(new URL("production.json", directory), JSON.stringify(config), {
  mode: 0o600,
});
