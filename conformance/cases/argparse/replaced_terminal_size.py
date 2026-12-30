# behaviour: argparse.ArgumentParser.format_help.uses-a-replaced-terminal-size
import argparse
import os
import shutil

os.environ.pop("COLUMNS", None)
shutil.get_terminal_size = lambda fallback=(80, 24): os.terminal_size((40, 24))
parser = argparse.ArgumentParser(prog="tool")
parser.add_argument("--name", help="a long help text that needs more than one line")
print(parser.format_help())
