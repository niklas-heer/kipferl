import { Fragment, type ReactNode } from "react";
import { parseAnsi, plainText } from "@/lib/ansi";
import type { Command } from "@/lib/home-data";
import { pythonTokens } from "@/lib/python-tokens";
import styles from "./code.module.css";
import { CopyButton } from "./copy-button";

function Window({
  title,
  copy,
  children,
}: {
  title: string;
  copy?: { text: string; label: string };
  children: ReactNode;
}) {
  return (
    <div className={styles.window}>
      <div className={styles.bar}>
        <span>{title}</span>
        {copy && <CopyButton {...copy} />}
      </div>
      {children}
    </div>
  );
}

export function Script({ name, source }: { name: string; source: string }) {
  return (
    <Window title={name} copy={{ text: `${source}\n`, label: name }}>
      {/* biome-ignore lint/a11y/noNoninteractiveTabindex: a long line has to scroll with the keyboard */}
      <section className={styles.code} aria-label={name} tabIndex={0}>
        <pre>
          <code>
            {pythonTokens(source).map(({ start, text, kind }) => (
              <span key={start} className={kind && styles[kind]}>
                {text}
              </span>
            ))}
          </code>
        </pre>
      </section>
    </Window>
  );
}

function Output({ text }: { text: string }) {
  return (
    <samp>
      {parseAnsi(text).map(({ start, text, bold, dim, tone }) => (
        <span
          key={start}
          className={
            [bold && styles.bold, dim && styles.dim, tone && styles[tone]]
              .filter(Boolean)
              .join(" ") || undefined
          }
        >
          {text}
        </span>
      ))}
    </samp>
  );
}

/**
 * Recorded commands with what they printed. Text wraps on small screens. Tables
 * and drawings scroll, because they make no sense with broken lines.
 */
export function Terminal({
  title,
  commands,
  copyLabel,
  layout = "text",
}: {
  title: string;
  commands: Command[];
  copyLabel?: string;
  layout?: "text" | "table" | "drawing";
}) {
  const text = commands.map(({ command }) => `${command}\n`).join("");
  return (
    <Window
      title={title}
      copy={copyLabel ? { text, label: copyLabel } : undefined}
    >
      <section
        className={`${styles.output} ${styles[layout] ?? ""}`}
        aria-label={`Output of ${commands.map(({ command }) => command).join(", ")}`}
        tabIndex={layout === "text" ? undefined : 0}
      >
        {commands.map(({ command, output }) => (
          <pre key={command}>
            <kbd>
              <b aria-hidden="true">$ </b>
              {/* A command wraps between its words, never inside --dry-run. */}
              {command.split(" ").map((word, index) => (
                // biome-ignore lint/suspicious/noArrayIndexKey: a recording never changes
                <Fragment key={index}>
                  {index > 0 && " "}
                  <span>{word}</span>
                </Fragment>
              ))}
            </kbd>
            <Output text={output} />
          </pre>
        ))}
      </section>
    </Window>
  );
}

/** The one line of a recording that contains `part`, without its colours. */
export function lineWith(commands: Command[], part: string) {
  const line = commands
    .flatMap(({ output }) => plainText(output).split("\n"))
    .find((line) => line.includes(part));
  if (!line) throw new Error(`No recorded line contains ${part}`);
  return line.trim();
}
