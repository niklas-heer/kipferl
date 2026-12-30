# behaviour: builtins.reversed.list-asks-for-the-length-first
# known-failure: iterators have no __length_hint__, so list() does not ask for the length
# known-signature: stdout line 3: expected 'length', got 'item 1'
# known-about: builtins.list, builtins.reversed
class Sequence:
    def __len__(self):
        print("length")
        return 2

    def __getitem__(self, index):
        print("item", index)
        return index


backwards = reversed(Sequence())
print("made")
print(list(backwards))
