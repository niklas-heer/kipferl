#!/usr/bin/env python3
"""Measure how long a script takes with CPython and as a built Kipferl app.

The homepage reads the result from startup_cpython.json. Run this again after a
release, with the published kipferl and nothing else busy:

    python3 benchmarks/startup_cpython.py --kipferl ./kipferl --python python3.12

Both sides run the same file: `python3.12 startup_hi.py` and the app that
`kipferl build startup_hi.py` made. One round starts each program once, in random
order. Rounds come in blocks. A block counts only if the other programs of the
computer used little processor time while it ran. The measurement ends when
enough blocks count and the medians of their first and second half agree.

fib.py is no start: it calculates for a while. Kipferl is slower there, and the
homepage says so. It runs in one of five rounds, because it takes longer.
"""
import argparse
import datetime
import json
import os
import platform
import random
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

BENCH_DIR = Path(__file__).resolve().parent
OUTPUT = BENCH_DIR / "startup_cpython.json"
PROGRAMS = {
    "startup_hi.py": "Hello world",
    "startup_cli.py": "A tool with argparse and json",
}
CALCULATION = {"fib.py": "A recursive fib(30)"}
SELDOM = 5


def say(text):
    print(text, file=sys.stderr, flush=True)


def busy_and_total():
    """Processor time since the start of the computer, for all cores, in ticks."""
    fields = [int(value) for value in Path("/proc/stat").read_text().split("\n", 1)[0].split()[1:9]]
    return sum(fields) - fields[3] - fields[4], sum(fields)


def own_ticks():
    used = os.times()
    seconds = used.user + used.system + used.children_user + used.children_system
    return seconds * os.sysconf("SC_CLK_TCK")


class Others:
    """The share of the processor that other programs used since this was made."""

    def __init__(self):
        self.busy, self.total = busy_and_total()
        self.own = own_ticks()

    def share(self):
        busy, total = busy_and_total()
        others = (busy - self.busy) - (own_ticks() - self.own)
        return max(others, 0) / max(total - self.total, 1)


def start(command):
    begin = time.perf_counter_ns()
    subprocess.run(command, stdout=subprocess.DEVNULL, check=True)
    return (time.perf_counter_ns() - begin) / 1e6


def wait_until_calm(limit, deadline):
    while True:
        others = Others()
        time.sleep(1)
        if others.share() <= limit:
            return
        if time.monotonic() > deadline:
            raise SystemExit("The computer was busy all the time. Nothing was written.")


def run_block(commands, rounds):
    times = {key: [] for key in commands}
    for number in range(rounds):
        due = [key for key in commands if key[0] not in CALCULATION or number % SELDOM == 0]
        for key in random.sample(due, len(due)):
            times[key].append(start(commands[key]))
    return times


def medians(blocks):
    return {key: statistics.median([value for block in blocks for value in block[key]]) for key in blocks[0]}


def spread(blocks):
    """The largest difference between the medians of the first and the second half."""
    half = len(blocks) // 2
    first, second = medians(blocks[:half]), medians(blocks[half:])
    return max(abs(first[key] - second[key]) / min(first[key], second[key]) for key in first)


def measure(commands, options):
    deadline = time.monotonic() + options.max_minutes * 60
    run_block(commands, SELDOM)
    blocks = []
    while True:
        wait_until_calm(options.max_others, deadline)
        others = Others()
        block = run_block(commands, options.rounds)
        share = others.share()
        if share > options.max_others:
            say(f"left out a block: other programs used {share:.0%} of the processor")
            continue
        blocks.append(block)
        if len(blocks) < options.blocks:
            continue
        blocks = blocks[-options.blocks:]
        found = spread(blocks)
        say(f"{len(blocks)} blocks, the halves differ by {found:.1%}")
        if found <= options.max_spread:
            return blocks
        if time.monotonic() > deadline:
            raise SystemExit(f"The results still differ by {found:.1%}. Nothing was written.")


def cpu_name():
    for line in Path("/proc/cpuinfo").read_text().splitlines():
        if line.startswith("model name"):
            return line.split(":", 1)[1].split(" w/ ")[0].strip()
    return platform.processor() or platform.machine()


def output_of(command):
    return subprocess.run(command, capture_output=True, text=True, check=True).stdout.strip()


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--kipferl", type=Path, required=True, help="the published kipferl for this computer")
    parser.add_argument("--python", required=True, help="CPython to compare with")
    parser.add_argument("--rounds", type=int, default=20, help="starts of each program per block (default: 20)")
    parser.add_argument("--blocks", type=int, default=16, help="blocks that have to count (default: 16)")
    parser.add_argument("--machine", help="name of the computer in the result (default: its processor)")
    parser.add_argument("--max-others", type=float, default=0.05, help="share of the processor that other programs may use (default: 0.05)")
    parser.add_argument("--max-spread", type=float, default=0.03, help="allowed difference between both halves (default: 0.03)")
    parser.add_argument("--max-minutes", type=float, default=60, help="give up after this time (default: 60)")
    parser.add_argument("--output", type=Path, default=OUTPUT)
    options = parser.parse_args()
    if platform.system() != "Linux":
        raise SystemExit("This script reads /proc/stat, so it needs Linux.")

    kipferl = str(options.kipferl.resolve())
    with tempfile.TemporaryDirectory() as folder:
        commands, sizes = {}, {}
        for script in PROGRAMS | CALCULATION:
            source, app = str(BENCH_DIR / script), Path(folder) / Path(script).stem
            subprocess.run([kipferl, "build", source, "-o", str(app)], check=True, stdout=subprocess.DEVNULL)
            commands[script, "cpython"] = [options.python, source]
            commands[script, "kipferl"] = [str(app)]
            sizes[script] = app.stat().st_size
            if output_of(commands[script, "cpython"]) != output_of(commands[script, "kipferl"]):
                raise SystemExit(f"{script} prints something else in Kipferl than in CPython")
        blocks = measure(commands, options)

    result = medians(blocks)
    describe = lambda script, title: {
        "script": f"benchmarks/{script}",
        "title": title,
        "cpython_ms": round(result[script, "cpython"], 2),
        "kipferl_ms": round(result[script, "kipferl"], 2),
        "app_bytes": sizes[script],
        "starts": sum(len(block[script, "kipferl"]) for block in blocks),
    }
    data = {
        "date": datetime.date.today().isoformat(),
        "kipferl": output_of([kipferl, "--version"]).split()[-1].lstrip("v"),
        "python": platform_python(options.python),
        "machine": {"processor": options.machine or cpu_name(), "system": platform.system(), "architecture": platform.machine()},
        "method": {
            "value": "median, from the start of the process to its end",
            "order": "each round starts every program once, in random order",
            "other_programs": f"used at most {options.max_others:.0%} of the processor",
            "script": "benchmarks/startup_cpython.py",
        },
        "programs": [describe(*item) for item in PROGRAMS.items()],
        "calculation": describe(*next(iter(CALCULATION.items()))),
    }
    options.output.write_text(json.dumps(data, indent=2) + "\n")
    say(json.dumps(data, indent=2))


def platform_python(command):
    return output_of([command, "-c", "import platform; print(platform.python_version())"])


if __name__ == "__main__":
    main()
