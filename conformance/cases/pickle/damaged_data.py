# behaviour: pickle.loads.refuses-damaged-data
# behaviour: pickle.load.refuses-damaged-data
import io
import pickle

whole = pickle.dumps({"key": [1, 2.5, "text", b"bytes", (1, 2), {3}], "other": None}, 4)
outcomes = {}
for end in range(len(whole)):
    try:
        pickle.loads(whole[:end])
        outcome = "read"
    except (pickle.UnpicklingError, EOFError) as error:
        outcome = f"{type(error).__name__}: {error}"
    outcomes[outcome] = outcomes.get(outcome, 0) + 1
print(outcomes)

for data in [b"", b".", b"\x80", b"N", b"(.", b"N(.", b"a.", b"Na.", b"e.", b"(e.", b"](NNe", b"s.", b"}Ns.", b"}(Nu.",
             b"(Nd.", b"t.", b"\x85.", b"(N\x86.", b"0.", b"1.", b"2.", b"\xff.", b"!.", b"'.", b"\n", b"garbage",
             b"Pid\n.", b"NQ.", b"h\x05.", b"g5\n.", b"p1\nN.", b"\x94.", b"K", b"I\n.", b"\x8b\xff\xff\xff\xff.",
             b"Sabc\n.", b"T\xff\xff\xff\xff.", b"X\x05\x00\x00\x00ab", b"C\x05a.", b"\x97.", b"cos", b"c\n\n.",
             b"\x80\x04N\x8c\x04nope\x93.", b"\x93.", b"cbuiltins\nint\nN\x81.", b"N)\x81.", b"N)}\x92.", b"(o.",
             b"NNb.", b"\x82\x00.", b"\x95\x09\x00\x00\x00\x00\x00\x00\x00N.", b"(((((", b"PK\n0\n\x1f"]:
    for read in (pickle.loads, lambda data: pickle.load(io.BytesIO(data))):
        try:
            read(data)
        except (pickle.UnpicklingError, EOFError) as error:
            print(data, type(error).__name__, error)

for data in [b"\x80\x06.", b"gx\n.", b"Np-1\n.", b"Ix\n.", b"Fx\n.", b"S'\\x4'\n.", b"\x82\x01.", b"cnope\nx\n.",
             b"NNR.", b"N)R.", b"\x8d\xff\xff\xff\xff\xff\xff\xff\xff."]:
    try:
        pickle.loads(data)
    except (ValueError, ImportError, TypeError, OverflowError) as error:
        print(data, type(error).__name__, error)
