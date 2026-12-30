# behaviour: syntax.Attribute.instance-attribute-hides-a-method-of-the-class
# known-failure: a direct call runs the function of the class, even when the instance has an attribute with that name
# known-signature: stdout line 1: expected 'method attribute', got 'method method'
class Service:
    def __init__(self, load=None):
        if load is not None:
            self.load = load

    def load(self):
        return "method"

    def run(self):
        return self.load()


print(Service().run(), Service(lambda: "attribute").run())
service = Service()
service.load = lambda: "replaced"
print(service.load(), service.run())
