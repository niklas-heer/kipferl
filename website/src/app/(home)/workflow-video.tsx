"use client";

import { Play } from "lucide-react";
import { useRef, useState } from "react";
import type { Video } from "@/lib/home-data";
import { count } from "@/lib/site-counts";
import styles from "./video.module.css";

function clock(seconds: number) {
  const whole = Math.floor(seconds);
  return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, "0")}`;
}

export function WorkflowVideo({ video }: { video: Video }) {
  const { chapters, seconds, source, poster } = video;
  const player = useRef<HTMLVideoElement>(null);
  const pendingSeek = useRef<number | null>(null);
  const [active, setActive] = useState(0);
  const [started, setStarted] = useState(false);
  const [error, setError] = useState(false);
  function play(index: number) {
    const element = player.current;
    const chapter = chapters[index];
    if (!element || !chapter) return;
    setActive(index);
    if (element.readyState >= 1) element.currentTime = chapter.time;
    else pendingSeek.current = chapter.time;
    // The button disappears, so keyboard users continue on the video.
    element.focus({ preventScroll: true });
    void element.play().catch(() => setStarted(false));
  }
  return (
    <div className={styles.player}>
      <div className={styles.frame}>
        <video
          ref={player}
          controls={started}
          tabIndex={started ? 0 : -1}
          playsInline
          muted
          preload="none"
          width={1280}
          height={800}
          poster={poster}
          aria-label="Silent recording of a terminal. The chapters next to it say what happens."
          onPlay={() => {
            setStarted(true);
            void count("video");
          }}
          onError={() => setError(true)}
          onEnded={() => setStarted(false)}
          onLoadedMetadata={() => {
            if (pendingSeek.current !== null && player.current) {
              player.current.currentTime = pendingSeek.current;
              pendingSeek.current = null;
            }
          }}
          onTimeUpdate={() => {
            const time = player.current?.currentTime ?? 0;
            const index = chapters.findLastIndex(
              (chapter) => time >= chapter.time,
            );
            if (index >= 0) setActive(index);
          }}
        >
          <source src={source} type="video/mp4" />
        </video>
        {!started && !error && (
          <button
            className={styles.play}
            type="button"
            onClick={() => play(0)}
            aria-label={`Play the video, ${seconds} seconds`}
          >
            <span>
              <Play size={26} fill="currentColor" aria-hidden="true" />
            </span>
          </button>
        )}
        {error && (
          <p className={styles.error}>
            The video did not load. <a href={source}>Download it</a> or read the
            chapters.
          </p>
        )}
      </div>
      <ol className={styles.chapters}>
        {chapters.map((chapter, index) => (
          <li key={chapter.title}>
            <button
              type="button"
              aria-current={started && active === index ? "step" : undefined}
              onClick={() => play(index)}
            >
              <span className={styles.time}>{clock(chapter.time)}</span>
              <span>
                <strong>{chapter.title}</strong>
                <span>{chapter.detail}</span>
              </span>
            </button>
          </li>
        ))}
      </ol>
    </div>
  );
}
