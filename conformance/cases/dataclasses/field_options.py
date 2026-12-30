# behaviour: dataclasses.field.supports-every-option
from dataclasses import KW_ONLY, MISSING, dataclass, field, fields


@dataclass
class Job:
    name: str
    secret: str = field(repr=False, default="s")
    tags: list = field(default_factory=lambda: ["x"], metadata={"help": "labels"})
    _: KW_ONLY
    retries: int = 3
    timeout: float


print(Job("a", timeout=1.5), Job("a", "b", ["c"], retries=1, timeout=2))
print(Job("a", timeout=1).tags is Job("a", timeout=1).tags)
for item in fields(Job):
    print(item.name, item.init, item.repr, item.hash, item.compare, item.kw_only, item.default is MISSING, item.default_factory is MISSING, dict(item.metadata))
try:
    Job("a", "b", ["c"], 1, 2)
except TypeError as error:
    print(type(error).__name__)


@dataclass(kw_only=True)
class Options:
    first: int = 1
    second: int


print(Options(second=2))
for build in (lambda: field(default=1, default_factory=list), lambda: field(wrong=1)):
    try:
        build()
    except (TypeError, ValueError) as error:
        print(type(error).__name__)
