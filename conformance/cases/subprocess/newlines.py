# behaviour: subprocess.run.text-translates-line-ends
import subprocess

print(repr(subprocess.run(["printf", "a\\r\\nb\\rc\\n"], capture_output=True, text=True).stdout))
print(repr(subprocess.run(["printf", "\\377"], capture_output=True, encoding="utf-8", errors="replace").stdout))
try:
    subprocess.run(["printf", "\\377"], capture_output=True, text=True)
except UnicodeDecodeError as error:
    print(error)
