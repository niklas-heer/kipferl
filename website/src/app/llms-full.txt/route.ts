import { readChangelog } from "@/lib/changelog";
import { getLLMText, source } from "@/lib/source";

export const revalidate = false;

export async function GET() {
  const scan = source.getPages().map(getLLMText);
  const scanned = await Promise.all(scan);

  return new Response([...scanned, readChangelog()].join("\n\n"));
}
