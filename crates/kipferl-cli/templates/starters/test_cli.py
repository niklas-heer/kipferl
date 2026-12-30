# Run with: kipferl test
__IMPORT__

assert app.readable(512) == "512 B"
assert app.readable(3 * 1024 * 1024) == "3 MB"

assert app.version_of("no-such-program") is None

options = app.parse(["files", "src", "--top", "3"])
assert options.folder == "src"
assert options.top == 3

print("All tests passed")
