# behaviour: shutil.which.finds-a-program-on-path
# file: tools/run.sh "#!/bin/sh\n"
# known-failure: shutil.which() does not exist
# known-signature: AttributeError: 'module' object has no attribute 'which'
import os
import shutil

print(os.path.basename(shutil.which("cat")), shutil.which("no-such-program"))
print(shutil.which("run.sh", path="tools"))
os.chmod("tools/run.sh", 0o755)
print(shutil.which("run.sh", path="tools"), shutil.which("tools/run.sh"))
