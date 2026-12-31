import argparse
from collections import Counter
from pathlib import Path

parser = argparse.ArgumentParser()
parser.add_argument("folder", type=Path, help="where to look")
args = parser.parse_args()

files = filter(Path.is_file, args.folder.rglob("*"))
kinds = Counter(path.suffix or "no type" for path in files)
for kind, count in kinds.most_common():
    print(f"{count:5}  {kind}")
