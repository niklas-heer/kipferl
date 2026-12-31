import type { CSSProperties } from "react";
import {
  longDate,
  megabytes,
  milliseconds,
  type StartTimes,
  type Timing,
} from "@/lib/home-data";
import styles from "./start-times.module.css";

const sourceUrl = "https://github.com/niklas-heer/kipferl/blob/main";

function Bars({ timing, longest }: { timing: Timing; longest: number }) {
  const rows = [
    { name: "Kipferl", value: timing.kipferl_ms, own: true },
    { name: "CPython", value: timing.cpython_ms, own: false },
  ];
  return (
    <div className={styles.group}>
      <h3>{timing.title}</h3>
      <dl>
        {rows.map(({ name, value, own }) => (
          <div key={name} className={own ? styles.own : undefined}>
            <dt>{name}</dt>
            <dd style={{ "--share": value / longest } as CSSProperties}>
              <i aria-hidden="true" />
              {milliseconds(value)}
            </dd>
          </div>
        ))}
      </dl>
    </div>
  );
}

export function StartTimesChart({ times }: { times: StartTimes }) {
  const { programs, calculation, machine } = times;
  const longest = Math.max(...programs.map(({ cpython_ms }) => cpython_ms));
  const largest = Math.max(...programs.map(({ app_bytes }) => app_bytes));
  const slower = calculation.kipferl_ms / calculation.cpython_ms;
  return (
    <figure className={styles.chart}>
      <div className={styles.bars}>
        {programs.map((timing) => (
          <Bars key={timing.script} timing={timing} longest={longest} />
        ))}
      </div>
      <div className={styles.notes}>
        <p>
          <strong>{megabytes(largest)}</strong> is the size of each app.
        </p>
        <p>
          <strong>Long calculations are slower.</strong> {calculation.title}{" "}
          takes {milliseconds(calculation.kipferl_ms)} in Kipferl and{" "}
          {milliseconds(calculation.cpython_ms)} in CPython, so about{" "}
          {slower.toFixed(1)} times as long.
        </p>
      </div>
      <figcaption>
        Median of {programs[0].starts} runs each, from the start of the process
        to its end. {machine.processor}, {machine.system}. Kipferl{" "}
        {times.kipferl} and CPython {times.python}, {longDate(times.date)}.
        Shorter is better.{" "}
        <a href={`${sourceUrl}/benchmarks/startup_cpython.py`}>
          How we measured
        </a>
        , <a href={`${sourceUrl}/benchmarks/startup_cpython.json`}>data</a>.
      </figcaption>
    </figure>
  );
}
