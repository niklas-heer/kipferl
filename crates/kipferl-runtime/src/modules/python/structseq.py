# Tuples with named fields, such as os.stat_result and time.struct_time.
#
# The engine cannot subclass tuple yet, so this class behaves like one. The two
# names with "kipferl" tell isinstance(), `match` and json, as in named tuples.


class StructSequence:
    _kipferl_base = tuple
    __match_args__ = ()
    _fields = ()
    # Attributes after the tuple part.
    _extra = ()
    _title = ""

    def __init__(self, sequence, dict=None):
        if not hasattr(type(sequence), "__iter__"):
            raise TypeError("constructor requires a sequence")
        if dict is not None and not hasattr(dict, "keys"):
            raise TypeError("%s() takes a dict as second arg, if any" % self._title)
        values = tuple(sequence)
        fields = self._fields
        least, most = len(fields), len(fields) + len(self._extra)
        if not least <= len(values) <= most:
            limit, kind = (least, "an at least ") if len(values) < least else (most, "an at most ")
            raise TypeError(
                "%s() takes %s%d-sequence (%d-sequence given)"
                % (self._title, "a " if least == most else kind, limit, len(values))
            )
        self._kipferl_native = values[:least]
        names = self.__dict__
        for name, value in zip(fields, values):
            if name:
                names[name] = value
        rest = values[least:]
        for name in self._extra:
            if rest:
                names[name], rest = rest[0], rest[1:]
            elif dict and name in dict:
                names[name] = dict[name]
            elif name not in names:
                names[name] = None

    def __reduce__(self):
        return type(self), (self._kipferl_native, {name: getattr(self, name) for name in self._extra})

    @property
    def n_fields(self):
        return len(self._fields) + len(self._extra)

    @property
    def n_sequence_fields(self):
        return len(self._fields)

    def __len__(self):
        return len(self._kipferl_native)

    def __getitem__(self, index):
        return self._kipferl_native[index]

    def __iter__(self):
        return iter(self._kipferl_native)

    def __contains__(self, value):
        return value in self._kipferl_native

    def __hash__(self):
        return hash(self._kipferl_native)

    def __repr__(self):
        parts = []
        for name, value in zip(self._fields, self._kipferl_native):
            parts.append("%s=%s" % (name, repr(value)))
        return "%s(%s)" % (self._title, ", ".join(parts))

    def _other(self, other):
        if isinstance(other, StructSequence):
            return other._kipferl_native
        if isinstance(other, tuple):
            return tuple(other)
        return None

    def __eq__(self, other):
        other = self._other(other)
        return NotImplemented if other is None else self._kipferl_native == other

    def __ne__(self, other):
        other = self._other(other)
        return NotImplemented if other is None else self._kipferl_native != other

    # The engine defines only "<" for tuples.
    def __lt__(self, other):
        other = self._other(other)
        return NotImplemented if other is None else self._kipferl_native < other

    def __le__(self, other):
        other = self._other(other)
        return NotImplemented if other is None else not other < self._kipferl_native

    def __gt__(self, other):
        other = self._other(other)
        return NotImplemented if other is None else other < self._kipferl_native

    def __ge__(self, other):
        other = self._other(other)
        return NotImplemented if other is None else not self._kipferl_native < other

    def __add__(self, other):
        plain = self._other(other)
        if plain is None:
            raise TypeError('can only concatenate tuple (not "%s") to tuple'
                            % type(other).__name__)
        return self._kipferl_native + plain

    def __radd__(self, other):
        plain = self._other(other)
        return NotImplemented if plain is None else plain + self._kipferl_native

    def __mul__(self, count):
        return self._kipferl_native * count

    __rmul__ = __mul__

    def count(self, value, /):
        return self._kipferl_native.count(value)

    def index(self, value, start=0, stop=0x7fffffffffffffff, /):
        return self._kipferl_native.index(value, start, stop)
