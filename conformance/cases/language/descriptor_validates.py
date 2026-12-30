# behaviour: syntax.Attribute.descriptor-with-set-name-validates-values
class AtLeast:
    def __init__(self, minimum):
        self.minimum = minimum

    def __set_name__(self, owner, name):
        self.name = name

    def __get__(self, owner, owner_type=None):
        return self if owner is None else owner.__dict__[self.name]

    def __set__(self, owner, value):
        if value < self.minimum:
            raise ValueError(f"{self.name} must be at least {self.minimum}")
        owner.__dict__[self.name] = value


class Even(AtLeast):
    def __set__(self, owner, value):
        super().__set__(owner, value - value % 2)


class Account:
    balance, limit = AtLeast(0), Even(10)

    def __init__(self, balance, limit=10):
        self.balance, self.limit = balance, limit


account = Account(5, 13)
account.balance += 3
account.balance -= 1
print(account.__dict__, Account.balance.minimum, type(Account.limit).__name__)
for action in (lambda: Account(-1), lambda: setattr(account, "limit", 9), lambda: Account(1).missing):
    try:
        action()
    except (ValueError, AttributeError) as error:
        print(type(error).__name__, error)
print(account.__dict__)
