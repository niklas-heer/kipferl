# behaviour: shutil.get_archive_formats.lists-every-format
# profiles: full
# known-failure: bztar and xztar are missing
# known-signature: stdout line 1: expected '[(\'bztar\', "bzip2\'ed tar-file"), (\'gztar\', "gzip\'ed tar-file"), (\'tar\', \'uncompressed tar file\'), (\'xztar\', "xz\'ed tar-file"), (\'zip\', \'ZIP file\')]', got '...
import shutil

print(shutil.get_archive_formats())
