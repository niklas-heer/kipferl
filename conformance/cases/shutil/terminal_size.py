# behaviour: shutil.get_terminal_size.prefers-the-environment
import os
import shutil

print(shutil.get_terminal_size(), shutil.get_terminal_size((100, 50)))
os.environ["COLUMNS"] = "132"
print(shutil.get_terminal_size().columns, shutil.get_terminal_size().lines)
