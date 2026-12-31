"use client";

import { Check, Copy } from "lucide-react";
import { useEffect, useState } from "react";
import { count } from "@/lib/site-counts";
import styles from "./home.module.css";

/** Copies text. `label` names what is copied, such as "install command". */
export function CopyButton({
  text,
  label,
  counted = false,
}: {
  text: string;
  label: string;
  /** Only copies of the install command are counted. */
  counted?: boolean;
}) {
  const [status, setStatus] = useState<"idle" | "copied" | "failed">("idle");
  useEffect(() => {
    if (status === "idle") return;
    const timer = setTimeout(() => setStatus("idle"), 2500);
    return () => clearTimeout(timer);
  }, [status]);
  async function copy() {
    try {
      await navigator.clipboard.writeText(text);
      if (counted) void count("install");
      setStatus("copied");
    } catch {
      setStatus("failed");
    }
  }
  const name = label[0].toUpperCase() + label.slice(1);
  return (
    <>
      <button
        type="button"
        className={styles.copyButton}
        onClick={copy}
        aria-label={status === "copied" ? `${name} copied` : `Copy ${label}`}
      >
        {status === "copied" ? <Check size={16} /> : <Copy size={16} />}
        <span aria-hidden="true">
          {status === "copied"
            ? "Copied"
            : status === "failed"
              ? "Select it"
              : "Copy"}
        </span>
      </button>
      <output className="sr-only">
        {status === "copied"
          ? `${name} copied`
          : status === "failed"
            ? `Copying failed. Select the ${label} by hand.`
            : ""}
      </output>
    </>
  );
}
