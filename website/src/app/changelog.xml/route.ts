import { loadReleases } from "@/lib/changelog";
import { renderChangelogFeed } from "@/lib/changelog-feed";

export const dynamic = "force-static";

export function GET() {
  return new Response(renderChangelogFeed(loadReleases()), {
    headers: { "Content-Type": "application/atom+xml; charset=utf-8" },
  });
}
