# behaviour: dataclasses.dataclass.frozen-instances-refuse-changes
from dataclasses import FrozenInstanceError, dataclass, field, replace


@dataclass(frozen=True)
class Setting:
    name: str
    values: list = field(default_factory=list)
    upper: str = field(init=False, default="")

    def __post_init__(self):
        object.__setattr__(self, "upper", self.name.upper())


setting = Setting("mode")
print(setting)
for change in (lambda: setattr(setting, "name", "x"), lambda: delattr(setting, "name")):
    try:
        change()
    except FrozenInstanceError as error:
        print(type(error).__name__, error, isinstance(error, AttributeError))
try:
    setting.name = "other"
except AttributeError as error:
    print(type(error).__name__, error)
setting.values.append(1)
print(setting, replace(setting, name="new"))
