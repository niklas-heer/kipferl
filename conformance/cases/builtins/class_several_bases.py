# behaviour: builtins.isinstance.knows-every-base-of-a-class
# known-failure: a class has only one base class
# known-signature: TypeError: Kipferl does not support classes with several bases yet ('Duck' has 'Walker' and 'Swimmer')
# known-about: syntax.ClassDef
class Walker:
    def move(self):
        return "walks"


class Swimmer:
    def dive(self):
        return "dives"


class Duck(Walker, Swimmer):
    pass


print(Duck().move(), Duck().dive())
print(isinstance(Duck(), Walker), isinstance(Duck(), Swimmer))
