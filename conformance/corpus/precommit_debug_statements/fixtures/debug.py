import json, pdb
from ipdb import set_trace


class Service:
    def run(self, data):
        if data:
            breakpoint()
        return [json.dumps(x) for x in data if breakpoint()]
