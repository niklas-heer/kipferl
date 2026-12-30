# Run with: kipferl test
__IMPORT__

items = app.packing_list("Rainy", ["Book"])
assert "Umbrella" in items
assert items[-1] == "Book"

assert app.as_markdown("Graz", ["Book"]) == "# Trip to Graz\n\n- [ ] Book\n"

print("All tests passed")
