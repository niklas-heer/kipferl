# behaviour: zoneinfo.ZoneInfoNotFoundError.names-its-module
# behaviour: zoneinfo.InvalidTZPathWarning.names-its-module
import zoneinfo

for kind in (zoneinfo.ZoneInfoNotFoundError, zoneinfo.InvalidTZPathWarning):
    print(kind, kind.__name__, kind.__module__, kind.__bases__)
for error in (KeyError("another"), zoneinfo.ZoneInfoNotFoundError("own")):
    try:
        raise error
    except zoneinfo.ZoneInfoNotFoundError as caught:
        print("ZoneInfoNotFoundError", type(caught).__name__, caught.args)
    except KeyError as caught:
        print("KeyError", type(caught).__name__, caught.args)
