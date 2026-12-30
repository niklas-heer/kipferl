# behaviour: enum.Enum.passes-tuples-to-the-constructor
from enum import Enum


class Planet(Enum):
    EARTH = (5.976e24, 6.37814e6)
    MARS = (6.421e23, 3.3972e6)

    def __init__(self, mass, radius):
        self.mass = mass
        self.radius = radius

    @property
    def gravity(self):
        return round(6.67430e-11 * self.mass / (self.radius * self.radius), 2)


class Unit(Enum):
    KILO = ("k", 1000)
    MEGA = ("M", 1000000)

    def __new__(cls, symbol, factor):
        member = object.__new__(cls)
        member._value_ = symbol
        member.factor = factor
        return member

    def __str__(self):
        return self.value


print(Planet.EARTH.gravity, Planet.MARS.gravity, Planet.EARTH.value, Planet((6.421e23, 3.3972e6)).name)
print(Unit("k").factor, Unit.MEGA, repr(Unit.MEGA), [unit.factor for unit in Unit])
