import { relay } from "../../../../counters/relay";

// Next.js reserves directories that start with an underscore. The encoded
// directory exposes /_events without changing the existing public routes.
export function POST(request: Request) {
  return relay(request);
}
