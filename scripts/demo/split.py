import argparse
import tui

cli = argparse.ArgumentParser()
cli.add_argument("bill", type=float)
cli.add_argument("people", nargs="+")
args = cli.parse_args()

each = args.bill / len(args.people)
rows = [["Who", "Pays"]]
for name in args.people:
    rows.append([name, f"{each:.2f}"])
tui.table(rows, headers=True, border_color="cyan")
