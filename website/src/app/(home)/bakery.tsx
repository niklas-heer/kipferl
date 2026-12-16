"use client";

import {
  Check,
  Copy,
  FileCode2,
  Package,
  Play,
  RotateCcw,
  Terminal,
} from "lucide-react";
import Image from "next/image";
import { useState } from "react";
import { count } from "@/lib/site-counts";
import styles from "./bakery.module.css";

const examples = [
  {
    name: "trays",
    lines: ["capacity = 12", "trays = (order + 11) // capacity"],
    display: 'f"Baking trays: {trays}"',
    result: (order: number) => `Baking trays: ${Math.ceil(order / 12)}`,
  },
  {
    name: "flour",
    lines: ["grams = 25", "flour = order * grams"],
    display: 'f"Flour: {flour} g"',
    result: (order: number) => `Flour: ${order * 25} g`,
  },
  {
    name: "price",
    lines: ["cents = order * 175", "total = cents / 100"],
    display: 'f"Total: {total:.2f} EUR"',
    result: (order: number) => `Total: ${(order * 1.75).toFixed(2)} EUR`,
  },
];

export function Bakery() {
  const [sample, setSample] = useState(examples[0]);
  const [order, setOrder] = useState(24);
  const [step, setStep] = useState<"ready" | "ran" | "built">("ready");
  const [copy, setCopy] = useState<"idle" | "copied" | "failed">("idle");
  const { name, lines, display, result } = sample;
  const source = [`order = ${order}`, ...lines, `print(${display})`].join("\n");
  const ran = step !== "ready";
  const built = step === "built";
  function change() {
    setStep("ready");
    setCopy("idle");
    void count("edit");
  }
  async function copyScript() {
    try {
      await navigator.clipboard.writeText(source);
      setCopy("copied");
    } catch {
      setCopy("failed");
    }
  }
  function advance() {
    if (built) {
      setStep("ready");
    } else {
      void count(ran ? "build" : "run");
      setStep(ran ? "built" : "ran");
    }
  }
  return (
    <section className={styles.bakery} id="try" aria-labelledby="try-title">
      <div className={styles.intro}>
        <h2 id="try-title">A little CLI for a bakery.</h2>
        <p>
          Pick a script, change the order and turn it into a standalone command.
        </p>
      </div>
      <div className={styles.workbench}>
        <div className={styles.editor}>
          <fieldset className={styles.files}>
            <legend className="sr-only">Sample script</legend>
            {examples.map((example) => (
              <button
                type="button"
                key={example.name}
                aria-pressed={sample === example}
                onClick={() => {
                  if (sample === example) return;
                  setSample(example);
                  change();
                }}
              >
                <FileCode2 size={15} />
                {example.name}.py
              </button>
            ))}
          </fieldset>
          <div className={styles.body}>
            <fieldset className={styles.quantity}>
              <legend className="sr-only">Pastries in the order</legend>
              <span>Pastries</span>
              {[8, 24, 50].map((amount) => (
                <button
                  type="button"
                  key={amount}
                  aria-pressed={order === amount}
                  onClick={() => {
                    if (amount === order) return;
                    setOrder(amount);
                    change();
                  }}
                >
                  {amount}
                </button>
              ))}
            </fieldset>
            <pre className={styles.source}>
              <code>
                <span>order</span> = <b>{order}</b>
                {"\n"}
                {lines[0]}
                {"\n"}
                {lines[1]}
                {"\n"}
                <em>print</em>(<span>{display}</span>)
              </code>
            </pre>
            <div className={styles.controls}>
              <button type="button" className={styles.action} onClick={advance}>
                {built ? (
                  <RotateCcw size={16} />
                ) : ran ? (
                  <Package size={17} />
                ) : (
                  <Play size={16} fill="currentColor" />
                )}
                {built ? "Start over" : ran ? "Build & run" : "Run script"}
              </button>
              <button
                type="button"
                className={styles.copy}
                onClick={copyScript}
              >
                {copy === "copied" ? <Check size={15} /> : <Copy size={15} />}
                {copy === "copied" ? "Copied" : "Copy script"}
              </button>
            </div>
            {copy === "failed" && (
              <output>Select the code above to copy it.</output>
            )}
          </div>
        </div>
        <div className={styles.board}>
          <div className={styles.ticket}>
            <div className={styles.head}>
              <Image src="/kipferl-logo.png" alt="" width={38} height={38} />
              <div>
                <strong>Kipferl Bakery</strong>
                <small>ORDER × {order}</small>
              </div>
              <Terminal size={19} aria-hidden="true" />
            </div>
            <output className={styles.output} aria-atomic="true">
              <code>$ kipferl run {name}.py</code>
              {ran && <strong>{result(order)}</strong>}
              {built && (
                <>
                  <code>
                    $ kipferl build {name}.py -o {name}
                  </code>
                  <code>$ ./{name}</code>
                  <strong>{result(order)}</strong>
                </>
              )}
              <span>
                {built
                  ? `Same result. You can hand someone the file “${name}” for this platform. They don’t need Python or Kipferl.`
                  : ran
                    ? "Now package the script with its runtime and try the executable."
                    : "Run the script to see the result for this order."}
              </span>
            </output>
          </div>
        </div>
      </div>
      <p className={styles.note}>
        This simulation shows results checked with Kipferl 0.9.4 on Apple
        Silicon. Your browser runs no Python and creates no files.{" "}
        <a href="/docs/getting-started/installation">
          Install Kipferl to build locally.
        </a>
      </p>
    </section>
  );
}
