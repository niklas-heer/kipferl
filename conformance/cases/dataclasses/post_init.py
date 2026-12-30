# behaviour: dataclasses.dataclass.calls-post-init-with-initvars
from dataclasses import InitVar, dataclass, field, fields
from typing import ClassVar


@dataclass
class Box:
    width: int
    scale: InitVar[int] = 1
    area: int = field(init=False)
    unit: str = field(init=False, default="cm")
    count: ClassVar[int] = 0

    def __post_init__(self, scale):
        self.area = self.width * scale


print(Box(3), Box(3, 4), Box(3, scale=5).area, Box.count)
print([f.name for f in fields(Box)])
print([f.name for f in fields(Box(1))])
