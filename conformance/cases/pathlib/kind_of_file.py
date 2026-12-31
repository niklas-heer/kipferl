# behaviour: pathlib.Path.exists.follows-a-link
# behaviour: pathlib.Path.is_file.is-false-for-folders-and-missing-files
# behaviour: pathlib.Path.is_symlink.sees-a-broken-link
# behaviour: pathlib.Path.read_bytes.gives-the-raw-content
# file: folder/data.bin b"\x00\xff\r\n\xc3\xa9"
# file: empty.txt ""
from pathlib import Path

Path("good").symlink_to("folder/data.bin")
Path("broken").symlink_to("nowhere")
Path("to_folder").symlink_to("folder")
for name in ("folder", "folder/data.bin", "empty.txt", "good", "broken", "to_folder", "missing", "empty.txt/below", "", "a\0b"):
    path = Path(name)
    print(repr(name), path.exists(), path.is_file(), path.is_symlink())
print(Path("good").read_bytes(), Path("empty.txt").read_bytes())
for name in ("missing", "folder"):
    try:
        Path(name).read_bytes()
    except OSError as error:
        print(type(error).__name__, error)
