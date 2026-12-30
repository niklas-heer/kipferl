# behaviour: subprocess.Popen.terminate.gives-a-negative-returncode
import signal
import subprocess

process = subprocess.Popen(["sleep", "3"])
process.terminate()
print(process.wait(), process.poll())
process.terminate()
process = subprocess.Popen(["sleep", "3"])
process.send_signal(signal.SIGINT)
print(process.wait())
try:
    subprocess.run(["sh", "-c", "kill -9 $$"], check=True)
except subprocess.CalledProcessError as error:
    print(error)
