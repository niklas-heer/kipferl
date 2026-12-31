import { readFileSync } from "node:fs";
import path from "node:path";
import { ImageResponse } from "next/og";

export const dynamic = "force-static";
export const alt =
  "Kipferl: turn a Python script into one executable. A mint-green oven bakes a script into golden crescent pastries.";
export const size = { width: 1200, height: 630 };
export const contentType = "image/png";

export default function OpenGraphImage() {
  const hero = readFileSync(
    path.join(process.cwd(), "src/app/(home)/opengraph-hero.png"),
  ).toString("base64");
  return new ImageResponse(
    <div
      style={{
        width: "100%",
        height: "100%",
        display: "flex",
        flexDirection: "column",
        alignItems: "center",
        background: "#101916",
        color: "#ecf3e8",
        fontFamily: "sans-serif",
      }}
    >
      <div
        style={{
          display: "flex",
          marginTop: 52,
          fontSize: 56,
          fontWeight: 700,
          letterSpacing: "-2px",
        }}
      >
        Turn a Python script into one executable
      </div>
      {/* biome-ignore lint/performance/noImgElement: next/image does not work inside an ImageResponse */}
      <img
        src={`data:image/png;base64,${hero}`}
        alt=""
        width={900}
        height={410}
        style={{ marginTop: 24 }}
      />
      <div style={{ display: "flex", marginTop: 22, fontSize: 28 }}>
        <span style={{ fontWeight: 700 }}>Kipferl</span>
        <span style={{ color: "#a9b9af", marginLeft: 16 }}>kipferl.dev</span>
      </div>
    </div>,
    size,
  );
}
