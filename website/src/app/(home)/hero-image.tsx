import styles from "./home.module.css";

// The image is transparent, so both themes share one file: nothing flashes when
// the theme changes, and nothing is loaded twice.
const wide = "(min-width: 721px)";
const large = [960, 1440, 1984];
const small = [480, 780, 1088];

function sources(name: string, widths: number[], type: string) {
  return widths
    .map((width) => `/hero/${name}-${width}.${type} ${width}w`)
    .join(", ");
}

export function HeroImage() {
  return (
    <picture className={styles.heroImage}>
      {["avif", "webp"].map((type) => (
        <source
          key={`wide-${type}`}
          media={wide}
          type={`image/${type}`}
          srcSet={sources("kipferl", large, type)}
          sizes="(min-width: 1312px) 1216px, 94vw"
          width={1984}
          height={904}
        />
      ))}
      <source
        type="image/avif"
        srcSet={sources("kipferl-small", small, "avif")}
        sizes="94vw"
      />
      <img
        src="/hero/kipferl-small-780.webp"
        srcSet={sources("kipferl-small", small, "webp")}
        sizes="94vw"
        width={1088}
        height={850}
        fetchPriority="high"
        decoding="async"
        alt="A mint-green oven bakes a Python script into golden crescent pastries, ready to be boxed and shared."
      />
    </picture>
  );
}
