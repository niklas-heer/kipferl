# Daily totals for kipferl.dev

The [Next.js route](../src/app/%255Fevents/%5Baction%5D/route.ts) accepts empty same-origin posts to `/_events/<action>`. It checks the origin, the browser’s privacy signals and a fixed list of actions. It sends a new empty request with just the action in the path to the Cloudflare Worker. It copies no headers from the visitor.

The Worker rate limits each action and calls the private `KipferlMetrics` service binding. It has no read access to the totals. A custom header blocks ordinary cross-site browser submissions. Anyone can imitate that header outside the browser, so use the counts as estimates. The demo keeps working if either service is unavailable.

## Deploy

Deploy the private receiver first. From this directory, set `COUNTER_SERVICE` to its Worker name. Use an authenticated Wrangler session in the account that owns the receiver.

```sh
node config.mjs
npx wrangler@4.173.1 deploy --config .wrangler/production.json --dry-run
npx wrangler@4.173.1 deploy --config .wrangler/production.json
```

Check that the deployed address matches `receiver` in [relay.ts](relay.ts). The website deploys separately through Vercel. Run `bun test ./counters/relay.test.mjs` from the website directory to test both halves with a fake binding.

To roll back, restore the previous Vercel deployment first. Keep the Worker and its binding available while the website still calls them.
