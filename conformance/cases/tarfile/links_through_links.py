# behaviour: tarfile.TarFile.extractall.follows-links-through-links
# behaviour: tarfile.tar_filter.refuses-members-that-leave-the-target
# behaviour: tarfile.fully_trusted_filter.extracts-everything
# behaviour: tarfile.TarFile.extractall.warns-without-a-filter
# profiles: full
import io
import os
import shutil
import tarfile
import warnings

FILE, LINK, HARD, FOLDER = tarfile.REGTYPE, tarfile.SYMTYPE, tarfile.LNKTYPE, tarfile.DIRTYPE
attacks = {
    "parent": [("../a", FILE, "")],
    "folder then link": [("a", FOLDER, ""), ("a/b", LINK, ".."), ("c", LINK, "a/b/.."), ("c/x", FILE, "")],
    "link of a link": [("x", LINK, "."), ("y", LINK, "x/.."), ("y/x", FILE, "")],
    "three links": [("p/q", FOLDER, ""), ("s", LINK, "p/q"), ("t", LINK, "s/../../.."), ("t/x", FILE, "")],
    "hard link of a link": [("s", LINK, "../../secret"), ("h", HARD, "s"), ("h", FILE, "")],
    "long name": [("n" * 300, FILE, "")],
    "long target": [("l", LINK, "n" * 5000)],
}
for name, members in attacks.items():
    for chosen in (None, tarfile.fully_trusted_filter, tarfile.tar_filter, tarfile.data_filter):
        shutil.rmtree("out", ignore_errors=True)
        os.makedirs("out/dest")
        with open("secret", "w") as file:
            file.write("safe")
        stream = io.BytesIO()
        with tarfile.open(fileobj=stream, mode="w") as archive:
            for path, kind, target in members:
                info = tarfile.TarInfo(path)
                info.type, info.linkname, info.mode, info.size = kind, target, 0o755, int(kind == FILE)
                archive.addfile(info, io.BytesIO(b"x"))
        stream.seek(0)
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always")
            try:
                with tarfile.open(fileobj=stream) as archive:
                    if chosen is None:
                        archive.extractall("out/dest")
                    else:
                        archive.extractall("out/dest", filter=chosen)
                result = "extracted"
            except Exception as error:
                result = f"{type(error).__name__} {error}".replace(os.getcwd(), "").replace("n" * 300, "N")
        found = sorted(os.path.join(folder, entry) for folder, folders, files in os.walk("out") for entry in folders + files if os.path.lexists(os.path.join(folder, entry)))
        with open("secret") as file:
            secret = file.read()
        print(name, chosen and chosen.__name__, result, found, secret, [(warning.category.__name__, str(warning.message)) for warning in caught])
