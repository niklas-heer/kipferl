"use client";

import { useSearchContext } from "fumadocs-ui/contexts/search";
import { Search } from "lucide-react";

// The small-screen slot is a direct child of the header's navigation list.
export function MobileSearch() {
  const { enabled, setOpenSearch } = useSearchContext();
  if (!enabled) return null;
  return (
    <li>
      <button
        type="button"
        data-search=""
        aria-label="Open Search"
        className="grid size-11 place-items-center"
        onClick={() => setOpenSearch(true)}
      >
        <Search size={18} />
      </button>
    </li>
  );
}
