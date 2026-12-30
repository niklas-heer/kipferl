# behaviour: subprocess.Popen.stdout-yields-lines-while-running
import subprocess

process = subprocess.Popen(["cat"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)
for word in ["one", "two"]:
    process.stdin.write(word + "\n")
    print(repr(process.stdout.readline()), process.poll())
process.stdin.close()
print(repr(process.stdout.read()), process.wait(), process.returncode)
with subprocess.Popen(["sh", "-c", "echo a; echo b"], stdout=subprocess.PIPE, text=True) as process:
    print([line.rstrip() for line in process.stdout])
print(process.returncode, process.stdout.closed)
