# behaviour: logging.shutdown.flushes-and-closes-the-handlers
import logging


class Handler(logging.Handler):
    def flush(self):
        print("flush", self.name)

    def close(self):
        print("close", self.name)
        super().close()


handlers = [Handler(), Handler()]
for number, handler in enumerate(handlers):
    handler.set_name(f"handler {number}")
print(logging.shutdown())
