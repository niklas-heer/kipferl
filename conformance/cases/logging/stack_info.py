# behaviour: logging.getLogger.stack-info-lists-the-calls
import logging


class Lines(logging.Handler):
    def emit(self, record):
        print(record.getMessage(), record.funcName)
        for line in record.stack_info.split("\n")[-6:]:
            print("   ", line.split('", ')[-1].strip())


logger = logging.getLogger("stack")
logger.addHandler(Lines())
logger.propagate = False


def inner():
    logger.warning("inner", stack_info=True)


def outer():
    inner()


outer()
