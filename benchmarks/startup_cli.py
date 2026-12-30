import argparse, json, subprocess, pathlib
p = argparse.ArgumentParser()
p.add_argument("--name", default="x")
print(json.dumps({"n": p.parse_args([]).name}))
