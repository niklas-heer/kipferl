# behaviour: builtins.open.keywords-work-after-importing-io
# known-failure: importing io brings back the old open(), which takes no keyword arguments
# known-signature: TypeError: nativefunc does not accept keyword arguments
import io

with open("out.txt", "w", encoding="utf-8") as handle:
    print(type(handle).__name__, handle.write("one\n"))
with open(file="out.txt", mode="rb") as handle:
    print(handle.read(), isinstance(handle, io.BufferedIOBase))
