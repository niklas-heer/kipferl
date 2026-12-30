# Run with: kipferl test
__IMPORT__

answer = {
    "full_name": "ada/engine",
    "stargazers_count": 1843,
    "language": None,
    "pushed_at": "2026-01-02T03:04:05Z",
}
assert app.table_row(answer) == ["ada/engine", "1,843", "-", "2026-01-02"]

options = app.parse(["ada/engine", "--json"])
assert options.repositories == ["ada/engine"]
assert options.json

print("All tests passed")
