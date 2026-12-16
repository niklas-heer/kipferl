type Action =
  | "view"
  | "edit"
  | "run"
  | "build"
  | "install"
  | "github"
  | "video";
const sent = new Set<Action>();

export async function count(action: Action) {
  if (
    !["https://www.kipferl.dev", "https://kipferl.dev"].includes(
      location.origin,
    ) ||
    navigator.webdriver ||
    navigator.doNotTrack === "1" ||
    (navigator as Navigator & { globalPrivacyControl?: boolean })
      .globalPrivacyControl ||
    document.visibilityState !== "visible" ||
    sent.has(action)
  )
    return;

  sent.add(action);
  try {
    await fetch(`/_events/${action}`, {
      method: "POST",
      headers: { "X-Site-Event": "1" },
      credentials: "omit",
      referrerPolicy: "no-referrer",
      redirect: "error",
      keepalive: true,
    });
  } catch {
    // The site and demo work even when the browser blocks counts.
  }
}

export function watchHomepage() {
  function view() {
    void count("view");
  }
  function github(event: MouseEvent) {
    if (!(event.target instanceof Element)) return;
    const link = event.target.closest("a");
    if (
      link?.href.startsWith("https://github.com/niklas-heer/kipferl/") ||
      link?.href === "https://github.com/niklas-heer/kipferl"
    )
      void count("github");
  }
  view();
  document.addEventListener("visibilitychange", view);
  document.addEventListener("click", github, true);
  return () => {
    document.removeEventListener("visibilitychange", view);
    document.removeEventListener("click", github, true);
  };
}
