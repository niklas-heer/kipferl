# behaviour: __future__.annotations.defers-evaluation
# known-failure[built]: kipferl build refuses to import __future__, although kipferl run knows it
# known-signature[built]: kipferl build failed: Error: Build failed: case.py:2: unsupported import '__future__'. Add a local __future__/__init__.py or __future__.py, use 'kipferl add <distribution>' for a compatible PyPI packa
from __future__ import annotations


def scale(value: Undefined, factor: list[Missing] = 2) -> Unknown:
    return value * factor


print(scale(3), scale(3, factor=4))
print(sorted(scale.__annotations__.items()))
