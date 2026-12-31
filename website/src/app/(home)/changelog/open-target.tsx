"use client";

import { useEffect } from "react";

/**
 * Opens the folded parts around the entry that the address names. New browsers
 * do this on their own, also without JavaScript. This helps the older ones.
 */
export function OpenTarget() {
  useEffect(() => {
    function open() {
      const id = decodeURIComponent(location.hash.slice(1));
      const target = id ? document.getElementById(id) : null;
      let closed = target?.closest<HTMLDetailsElement>("details:not([open])");
      if (!target || !closed) return;
      while (closed) {
        closed.open = true;
        closed = closed.parentElement?.closest<HTMLDetailsElement>(
          "details:not([open])",
        );
      }
      target.scrollIntoView();
    }
    open();
    addEventListener("hashchange", open);
    return () => removeEventListener("hashchange", open);
  }, []);
  return null;
}
