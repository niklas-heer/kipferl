#!/usr/bin/env python3
"""Run the examples of the homepage with a published Kipferl and keep what they print.

    python3 website/src/examples/record.py path/to/kipferl

The homepage shows recorded.json and bakery.json word for word, colours included.
Run this again after a release, or after a change to one of the scripts here.
Every command runs in a new temporary folder with an empty home folder. Nothing
is downloaded or published. The test in examples.test.ts fails if a script
changed after the last recording.
"""
import hashlib
import json
import os
import pty
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
SCRIPTS = ("filetypes.py", "pinger.py", "backup.py")
# What lies next to filetypes.py when it counts the files.
FILES = {".jpg": 14, ".pdf": 6, ".csv": 3}
ORDERS = (8, 24, 50)
BAKERY = {
    "trays": (["capacity = 12", "trays = (order + 11) // capacity"], 'f"Baking trays: {trays}"'),
    "flour": (["grams = 25", "flour = order * grams"], 'f"Flour: {flour} g"'),
    "price": (["cents = order * 175", "total = cents / 100"], 'f"Total: {total:.2f} EUR"'),
}


class Computer:
    """A temporary folder in which `kipferl` is on the PATH and nothing else is known."""

    def __init__(self, kipferl, root):
        self.root = Path(root)
        self.work = self.root / "work"
        self.work.mkdir()
        (self.root / "bin").mkdir()
        (self.root / "home").mkdir()
        (self.root / "bin/kipferl").symlink_to(kipferl)
        self.environment = {
            "HOME": str(self.root / "home"),
            "PATH": f"{self.root / 'bin'}:/usr/bin:/bin",
            "TERM": "xterm-256color",
            "LANG": "C.UTF-8",
        }

    def run(self, command, expected=0):
        """Run it in a terminal, because Kipferl prints colours only there."""
        main, side = pty.openpty()
        process = subprocess.Popen(["sh", "-c", command], cwd=self.work, env=self.environment, stdin=subprocess.DEVNULL, stdout=side, stderr=side)
        os.close(side)
        output = b""
        while True:
            try:
                data = os.read(main, 65536)
            except OSError:  # Linux reports the closed terminal this way.
                break
            if not data:
                break
            output += data
        os.close(main)
        status = process.wait()
        text = output.decode()
        if status != expected:
            raise SystemExit(f"{command} ended with {status} instead of {expected}:\n{text}")
        return {"command": command, "output": text.replace("\r\n", "\n").strip("\n")}


def record(kipferl):
    with tempfile.TemporaryDirectory() as root:
        computer = Computer(kipferl, root)
        for script in SCRIPTS:
            shutil.copy(HERE / script, computer.work)
        shown = {
            "check": [computer.run("kipferl check pinger.py", expected=1)],
            "terminal": [computer.run("kipferl run backup.py")],
            "release": [
                computer.run("kipferl release filetypes.py --version 1.0.0 --repository ada/filetypes --dry-run"),
                computer.run("kipferl release filetypes.py --version 1.0.0 --repository ada/filetypes --target linux-x86_64"),
            ],
        }
        plain = subprocess.run([kipferl, "--version"], capture_output=True, text=True, check=True).stdout
        version = plain.split("v")[-1].strip()
    with tempfile.TemporaryDirectory() as root:
        computer = Computer(kipferl, root)
        shutil.copy(HERE / "filetypes.py", computer.work)
        for kind, count in FILES.items():
            for number in range(count):
                (computer.work / f"{number}{kind}").touch()
        shown["build"] = [
            computer.run("kipferl check filetypes.py"),
            computer.run("kipferl build filetypes.py -o filetypes"),
            computer.run("./filetypes ."),
        ]
        size = (computer.work / "filetypes").stat().st_size
    return {
        "kipferl": version,
        "system": f"{os.uname().sysname} {os.uname().machine}",
        "app_bytes": size,
        "scripts": {script: hashlib.sha256((HERE / script).read_bytes()).hexdigest() for script in SCRIPTS},
        "commands": shown,
    }


def bakery(kipferl, version):
    samples = []
    for name, (lines, display) in BAKERY.items():
        results = {}
        for order in ORDERS:
            with tempfile.TemporaryDirectory() as root:
                computer = Computer(kipferl, root)
                source = "\n".join([f"order = {order}", *lines, f"print({display})"])
                (computer.work / f"{name}.py").write_text(source)
                ran = computer.run(f"kipferl run {name}.py")["output"]
                computer.run(f"kipferl build {name}.py -o {name}")
                # The app has to work alone, without the script and without Kipferl.
                (computer.work / f"{name}.py").unlink()
                (computer.root / "bin/kipferl").unlink()
                built = computer.run(f"./{name}")["output"]
            if ran != built:
                raise SystemExit(f"{name}.py with {order} prints {ran!r}, and the app prints {built!r}")
            results[str(order)] = built
        samples.append({"name": name, "lines": lines, "display": display, "results": results})
    return {"kipferl": version, "orders": ORDERS, "samples": samples}


def main():
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    kipferl = Path(sys.argv[1]).resolve()
    recorded = record(kipferl)
    results = {"recorded.json": recorded, "bakery.json": bakery(kipferl, recorded["kipferl"])}
    for name, data in results.items():
        (HERE / name).write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n")
    print(f"Recorded with Kipferl {recorded['kipferl']}")


if __name__ == "__main__":
    main()
