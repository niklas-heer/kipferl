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
import bakery from "@/examples/bakery.json";
import { count } from "@/lib/site-counts";
import styles from "./bakery.module.css";

// examples/record.py ran every combination with Kipferl and wrote this file.
const { samples } = bakery;

type Order = keyof (typeof samples)[number]["results"];
const orders = bakery.orders.map(String) as Order[];

export function Bakery() {
  const [sample, setSample] = useState(samples[0]);
  const [order, setOrder] = useState<Order>("24");
  const [step, setStep] = useState<"ready" | "ran" | "built">("ready");
  const [copy, setCopy] = useState<"idle" | "copied" | "failed">("idle");
  const { name, lines, display, results } = sample;
  const result = results[order];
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
        <h2 id="try-title">Try a script</h2>
        <p>
          Pick a script for a bakery, change the order and build it. This is a
          simulation: your browser runs no Python and creates no files. It shows
          what Kipferl {bakery.kipferl} printed when we ran these scripts on
          Linux.
        </p>
      </div>
      <div className={styles.workbench}>
        <div className={styles.editor}>
          <fieldset className={styles.files}>
            <legend className="sr-only">Sample script</legend>
            {samples.map((example) => (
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
              {orders.map((amount) => (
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
              <Image
                src="/kipferl-logo-small.png"
                alt=""
                width={38}
                height={38}
              />
              <div>
                <strong>Kipferl Bakery</strong>
                <small>{order} pastries</small>
              </div>
              <Terminal size={19} aria-hidden="true" />
            </div>
            <output className={styles.output} aria-atomic="true">
              <code>$ kipferl run {name}.py</code>
              {ran && <strong>{result}</strong>}
              {built && (
                <>
                  <code>
                    $ kipferl build {name}.py -o {name}
                  </code>
                  <code>$ ./{name}</code>
                  <strong>{result}</strong>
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
    </section>
  );
}
