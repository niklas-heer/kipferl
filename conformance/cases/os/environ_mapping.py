# behaviour: os.environ.is-a-mutable-mapping
# env: GIVEN=yes
import os

print(os.environ["GIVEN"], os.environ.get("MISSING"), os.environ.get("MISSING", "default"), "GIVEN" in os.environ)
os.environ["ADDED"] = "1"
print(os.getenv("ADDED"), os.environ.pop("ADDED"), "ADDED" in os.environ)
print(os.environ.setdefault("NEW", "2"), sorted(name for name in os.environ if name.startswith("NEW")))
try:
    os.environ["MISSING"]
except KeyError as error:
    print(type(error).__name__, error.args)
try:
    os.environ["NUMBER"] = 1
except TypeError as error:
    print(type(error).__name__, error.args)
