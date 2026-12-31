# behaviour: stat.S_IRUSR.lets-the-owner-read
# behaviour: stat.S_IWUSR.lets-the-owner-write
# behaviour: stat.S_IXUSR.lets-the-owner-run
# behaviour: stat.S_IRGRP.lets-the-group-read
# behaviour: stat.S_IROTH.lets-everybody-read
# file: tool.sh "echo hi\n"
import os
import stat

os.chmod("tool.sh", stat.S_IRUSR | stat.S_IWUSR)
print(oct(os.stat("tool.sh").st_mode), stat.filemode(os.stat("tool.sh").st_mode))
os.chmod("tool.sh", os.stat("tool.sh").st_mode | stat.S_IXUSR | stat.S_IRGRP | stat.S_IROTH)
print(oct(os.stat("tool.sh").st_mode), stat.filemode(os.stat("tool.sh").st_mode))
for bit in (stat.S_IRUSR, stat.S_IWUSR, stat.S_IXUSR, stat.S_IRGRP, stat.S_IROTH):
    print(oct(bit), bool(os.stat("tool.sh").st_mode & bit))
