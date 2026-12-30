# behaviour: secrets.choice.takes-its-argument-by-name
import secrets

print(secrets.choice(seq=["only"]), secrets.choice(seq="abc") in "abc", len({secrets.choice(seq=range(10**6)) for _ in range(5)}) > 1)
try:
    secrets.choice(seq=[])
except IndexError as error:
    print(error)
