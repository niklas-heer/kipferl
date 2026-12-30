# behaviour: subprocess.run.input-reaches-stdin
import subprocess

print(subprocess.run(["cat"], input=b"raw", capture_output=True).stdout)
print(repr(subprocess.run(["cat"], input="gr\xfcn\n", capture_output=True, text=True).stdout))
print(subprocess.run(["cat"], input="gr\xfcn", capture_output=True, encoding="latin-1").stdout)
print(subprocess.run(["true"], input=b"x" * 500000).returncode)
try:
    subprocess.run(["cat"], input="text", stdin=subprocess.PIPE)
except ValueError as error:
    print(error)
