/** The first stop of the Tab key. It shows only while it has the focus. */
export function SkipLink({ to }: { to: string }) {
  return (
    <a
      href={`#${to}`}
      className="sr-only focus:not-sr-only focus:fixed focus:top-2 focus:left-2 focus:z-50 focus:rounded-md focus:bg-fd-background focus:px-4 focus:py-2 focus:outline-3"
    >
      Skip to the content
    </a>
  );
}
