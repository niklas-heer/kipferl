import { ArrowRight } from "lucide-react";
import Image from "next/image";
import Link from "next/link";
import {
  longDate,
  megabytes,
  readCompatibility,
  readRecorded,
  readScript,
  readStartTimes,
  readVideo,
} from "@/lib/home-data";
import { stableVersion } from "@/lib/release";
import { Bakery } from "./bakery";
import { lineWith, Script, Terminal } from "./code";
import { CopyButton } from "./copy-button";
import { HeroImage } from "./hero-image";
import styles from "./home.module.css";
import { HomepageCounts } from "./homepage-counts";
import { StartTimesChart } from "./start-times";
import { WorkflowVideo } from "./workflow-video";

const installCommand = "brew install niklas-heer/tap/kipferl";
const repository = "https://github.com/niklas-heer/kipferl";
const quickStart = "/docs/getting-started/quick-start";
const limits = [
  <>
    <code>async</code> and <code>await</code>, threads and{" "}
    <code>multiprocessing</code>
  </>,
  "whole numbers beyond 64 bits. The program stops with an error",
  <>
    classes with several base classes, and classes that extend <code>int</code>,{" "}
    <code>str</code> or <code>list</code>
  </>,
  <>
    <code>__del__</code> methods. They never run
  </>,
  <>
    some modules, such as <code>decimal</code>, <code>ast</code> and{" "}
    <code>urllib.request</code>
  </>,
  "packages with native code, such as numpy",
];
const guides = [
  {
    title: "Quick start",
    text: "Create a project with a test and build it.",
    href: quickStart,
  },
  {
    title: "Recipes",
    text: "Tested examples for CSV files, web APIs and reports.",
    href: "/docs/guides/recipes",
  },
  {
    title: "Modules",
    text: "What the built-in terminal and data modules can do.",
    href: "/docs/modules",
  },
  {
    title: "Packaging",
    text: "Add data files, and build for another system.",
    href: "/docs/guides/packaging",
  },
];

function Heading({
  id,
  title,
  children,
}: {
  id: string;
  title: string;
  children?: React.ReactNode;
}) {
  return (
    <div className={styles.heading}>
      <h2 id={id}>{title}</h2>
      {children}
    </div>
  );
}

function More({ href, children }: { href: string; children: string }) {
  return (
    <Link href={href} className={styles.more}>
      {children} <ArrowRight size={16} aria-hidden="true" />
    </Link>
  );
}

export default function HomePage() {
  const recorded = readRecorded();
  const { build, check, release, terminal } = recorded.commands;
  const [plan, finished] = release;
  const tests = readCompatibility();
  const times = readStartTimes();
  const video = readVideo();
  const [amount, unit] = megabytes(recorded.app_bytes).split(" ");
  return (
    <div className={styles.home}>
      <HomepageCounts />
      <section className={`${styles.shell} ${styles.hero}`}>
        <div className={styles.heroText}>
          <h1>
            Turn a Python <span>command-line</span> script into one executable.
          </h1>
          <div>
            <p className={styles.lead}>
              Kipferl packs your script and its runtime into one small file that
              people run on macOS or Linux without installing Python.
            </p>
            <div className={styles.install}>
              <code>
                <span aria-hidden="true">$ </span>
                {installCommand}
              </code>
              <CopyButton
                text={installCommand}
                label="install command"
                counted
              />
            </div>
            <ul className={styles.heroLinks}>
              <li>
                <Link href={quickStart}>Quick start</Link>
              </li>
              <li>
                <Link href="/docs/getting-started/installation#stable-release">
                  Direct downloads
                </Link>
              </li>
              <li>
                <Link href="/changelog">New in {stableVersion}</Link>
              </li>
            </ul>
          </div>
        </div>
        <HeroImage />
      </section>

      <section
        className={`${styles.shell} ${styles.section}`}
        aria-labelledby="build"
      >
        <Heading id="build" title="Build your first executable">
          <p>
            This script counts the files in a folder by type. Save it as{" "}
            <code>filetypes.py</code>, then run the three commands.
          </p>
        </Heading>
        <div className={`${styles.columns} ${styles.scriptFirst}`}>
          <div className={styles.stack}>
            <Script name="filetypes.py" source={readScript("filetypes.py")} />
            <div className={styles.result}>
              <strong>
                {amount} <span>{unit}</span>
              </strong>
              <p>
                That is the whole app on Linux: your code and the runtime in one
                file. Give it to anyone with the same system and processor. They
                need neither Python nor Kipferl.
              </p>
            </div>
            <div className={styles.result}>
              <strong>
                4 <span>systems</span>
              </strong>
              <p>
                Add <code>--target</code> to build for another system: macOS or
                Linux, on ARM64 or x86_64. Kipferl asks before it downloads the
                parts for that.
              </p>
            </div>
            <More href={quickStart}>Follow the quick start</More>
          </div>
          <Terminal
            title="Terminal"
            commands={build}
            copyLabel="three commands"
          />
        </div>
      </section>

      <section
        className={`${styles.shell} ${styles.section}`}
        aria-labelledby="compatible"
      >
        <Heading id="compatible" title="Does my script work?">
          <p>
            Often, but not always. Kipferl runs Python 3.12 code on its own
            small runtime, not on CPython, the standard Python. Ask before you
            build: <code>kipferl check</code> reads your script and names the
            lines that will not work.
          </p>
        </Heading>
        <div className={styles.columns}>
          <div className={styles.stack}>
            <Terminal title="A script that uses asyncio" commands={check} />
            <p className={styles.small}>
              The check can miss a problem, so try the finished app as well.
            </p>
          </div>
          <div>
            <h3>What doesn't work yet</h3>
            <ul className={styles.limits}>
              {limits.map((limit, index) => (
                // biome-ignore lint/suspicious/noArrayIndexKey: the list never changes
                <li key={index}>{limit}</li>
              ))}
            </ul>
          </div>
        </div>
        <div className={styles.tests}>
          <div>
            <p className={styles.figure}>
              {tests.scripts.passing} <span>of {tests.scripts.total}</span>
            </p>
            <p>ordinary scripts run unchanged</p>
            <div className={styles.dots} aria-hidden="true">
              {Array.from({ length: tests.scripts.total }, (_, index) => (
                <i
                  // biome-ignore lint/suspicious/noArrayIndexKey: the dots are all the same
                  key={index}
                  data-passes={index < tests.scripts.passing}
                />
              ))}
            </div>
          </div>
          <div>
            <p className={styles.figure}>
              {tests.behaviours.passing.toLocaleString("en")}
            </p>
            <p>tested behaviours match CPython</p>
          </div>
          <div>
            <p className={styles.figure}>
              {tests.behaviours.failing.toLocaleString("en")}
            </p>
            <p>tested behaviours differ</p>
          </div>
          <div className={styles.testsText}>
            <p>
              We run the same code in CPython {tests.python} and in Kipferl on{" "}
              {tests.targets.join(", ")} and compare the results. What no test
              covers is not in these numbers.
            </p>
            <p className={styles.links}>
              <More href="/docs/guides/differences">
                Differences from CPython
              </More>
              <More href={`${repository}/blob/main/conformance/STATUS.md`}>
                All test results
              </More>
            </p>
          </div>
        </div>
      </section>

      <section className={styles.band} aria-labelledby="fast">
        <div className={`${styles.shell} ${styles.section}`}>
          <Heading id="fast" title="Starts fast, stays small">
            <p>
              A command-line tool often runs for a moment only, so its start
              matters. We timed the same scripts with CPython and as built apps.
            </p>
          </Heading>
          <StartTimesChart times={times} />
        </div>
      </section>

      <section
        className={`${styles.shell} ${styles.section}`}
        aria-labelledby="share"
      >
        <Heading id="share" title="Share it">
          <p>
            <code>kipferl release</code> builds your app for macOS and Linux and
            writes everything that people need to install it. It uploads nothing
            unless you ask for it.
          </p>
        </Heading>
        <div className={styles.wideRight}>
          <div className={styles.stack}>
            <ul className={styles.facts}>
              <li>
                <strong>An archive for each system.</strong> macOS on Apple
                Silicon and Intel, Linux on ARM64 and x86_64.
              </li>
              <li>
                <strong>Checksums included.</strong> The install script compares
                them before it installs anything.
              </li>
              <li>
                <strong>A Homebrew formula.</strong> Copy it into your tap, and{" "}
                <code>brew install</code> works too.
              </li>
            </ul>
            <More href="/docs/commands/release">Release an app</More>
          </div>
          <Terminal
            title="A dry run shows the plan"
            commands={[plan]}
            layout="table"
          />
        </div>
        <div className={styles.userLine}>
          <p>Once the files are on GitHub, this installs the app:</p>
          <code>{lineWith([finished], "curl -fsSL")}</code>
        </div>
      </section>

      <section
        className={`${styles.shell} ${styles.section}`}
        aria-labelledby="terminal"
      >
        <Heading id="terminal" title="A nicer terminal">
          <p>
            Boxes, tables and progress bars are built in with <code>tui</code>.
            Menus and prompts come with <code>input</code>. You install no
            packages for them.
          </p>
        </Heading>
        <div className={styles.columns}>
          <Script name="backup.py" source={readScript("backup.py")} />
          <div className={styles.stack}>
            <Terminal title="Terminal" commands={terminal} layout="drawing" />
            <More href="/docs/modules/tui">See what tui can draw</More>
          </div>
        </div>
      </section>

      <section
        className={`${styles.shell} ${styles.section}`}
        id="demo"
        aria-labelledby="video"
      >
        <Heading id="video" title={`Watch it in ${video.seconds} seconds`}>
          <p>
            A recording of a real terminal with Kipferl {video.version}. It has
            no sound.
          </p>
        </Heading>
        <WorkflowVideo video={video} />
      </section>

      <div className={styles.shell}>
        <Bakery />
      </div>

      <section
        className={`${styles.shell} ${styles.section}`}
        aria-labelledby="packages"
      >
        <div className={styles.packages}>
          <Heading id="packages" title="Packages from PyPI">
            <p>
              <code>kipferl add</code> installs packages that are written in
              pure Python, and locks their versions and checksums. It tells you
              if a package passed our tests with your version of Kipferl.
              Packages with native code do not work.
            </p>
            <p className={styles.links}>
              <More href="/docs/guides/packages">Add a package</More>
              <More href="/docs/guides/package-audit">Look up a package</More>
            </p>
          </Heading>
          <nav aria-labelledby="docs">
            <h2 id="docs">Read on</h2>
            <ul className={styles.guides}>
              {guides.map(({ title, text, href }) => (
                <li key={href}>
                  <Link href={href}>
                    <strong>{title}</strong>
                    <span>{text}</span>
                    <ArrowRight size={18} aria-hidden="true" />
                  </Link>
                </li>
              ))}
            </ul>
          </nav>
        </div>
        <p className={styles.small}>
          All commands and outputs on this page are recordings of Kipferl{" "}
          {recorded.kipferl} on {recorded.system}. The start times are from{" "}
          {longDate(times.date)}.
        </p>
      </section>

      <footer className={`${styles.shell} ${styles.footer}`}>
        <div>
          <Link href="/" className={styles.footerBrand}>
            <Image
              src="/kipferl-logo-small.png"
              alt=""
              width={28}
              height={28}
            />
            Kipferl
          </Link>
          <nav aria-label="Footer">
            <Link href="/docs">Docs</Link>
            <Link href="/changelog">Changelog</Link>
            <Link href="/blog">Blog</Link>
            <Link href="/docs/guides/development">Contribute</Link>
            <Link href={repository}>GitHub</Link>
            <a href="https://nheer.io/?v=1">More projects</a>
          </nav>
        </div>
        <p>
          Kipferl is open source under the MIT license. It is written in Rust
          and uses PocketPy.
        </p>
        <p>
          We count daily homepage views, example changes, runs, builds, install
          command copies, GitHub clicks and video starts. Each counts once per
          page load. The counter receives only the action name. Your code and
          order stay in this tab.
        </p>
      </footer>
    </div>
  );
}
