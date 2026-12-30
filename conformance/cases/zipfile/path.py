# behaviour: zipfile.Path.walks-an-archive
# profiles: full
# known-failure: zipfile.Path is missing, use a ZipFile instead
# known-signature: AttributeError: module 'zipfile' has no attribute 'Path'
import io
import zipfile

stream = io.BytesIO()
with zipfile.ZipFile(stream, "w") as archive:
    archive.writestr("folder/a.txt", "text")
print([(path.name, path.is_dir()) for path in zipfile.Path(stream).iterdir()])
