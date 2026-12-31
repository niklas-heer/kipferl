# behaviour: builtins.reversed.list-asks-for-the-length-first
# known-failure: list() does not ask for the length first, so a __len__ or __length_hint__ that does more than count does not run
# known-signature: stdout line 3: expected 'length', got 'item 1'
# known-about: builtins.list, builtins.reversed
# known-when: a class of yours has a __len__ or __length_hint__ that does more than count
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
