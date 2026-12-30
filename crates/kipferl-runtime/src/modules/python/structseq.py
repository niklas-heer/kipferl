# Tuples with named fields, such as os.stat_result and time.struct_time.
#
# The engine cannot subclass tuple yet, so this class behaves like one.


class StructSequence:
    __match_args__ = ()
    _fields = ()
    # Attributes after the tuple part.
    _extra = ()
    _title = ""

    def __init__(self, values, extra=None):
        values = tuple(values)
        fields = self._fields
        if len(values) != len(fields):
            raise TypeError(
                "%s() takes a %d-sequence (%d-sequence given)"
                % (self._title, len(fields), len(values))
            )
        self._values = values
        index = 0
        for name in fields:
            if name:
                setattr(self, name, values[index])
            index += 1
        for name in self._extra:
            setattr(self, name, None if extra is None else extra.get(name))

    @property
    def n_fields(self):
        return len(self._fields) + len(self._extra)

    @property
    def n_sequence_fields(self):
        return len(self._fields)

    def __len__(self):
        return len(self._values)

    def __getitem__(self, index):
        return self._values[index]

    def __iter__(self):
        return iter(self._values)

    def __contains__(self, value):
        return value in self._values

    def __hash__(self):
        return hash(self._values)

    def __repr__(self):
        parts = []
        for name, value in zip(self._fields, self._values):
            parts.append("%s=%s" % (name, repr(value)))
        return "%s(%s)" % (self._title, ", ".join(parts))

    def _other(self, other):
        if isinstance(other, StructSequence):
            return other._values
        if isinstance(other, tuple):
            return other
        return None

    def __eq__(self, other):
        other = self._other(other)
        return NotImplemented if other is None else self._values == other

    def __ne__(self, other):
        other = self._other(other)
        return NotImplemented if other is None else self._values != other

    # The engine defines only "<" for tuples.
    def __lt__(self, other):
        other = self._other(other)
        return NotImplemented if other is None else self._values < other

    def __le__(self, other):
        other = self._other(other)
        return NotImplemented if other is None else not other < self._values

    def __gt__(self, other):
        other = self._other(other)
        return NotImplemented if other is None else other < self._values

    def __ge__(self, other):
        other = self._other(other)
        return NotImplemented if other is None else not self._values < other

    def __add__(self, other):
        return self._values + tuple(other)

    def __mul__(self, count):
        return self._values * count

    def count(self, value):
        return self._values.count(value)

    def index(self, value):
        return self._values.index(value)
