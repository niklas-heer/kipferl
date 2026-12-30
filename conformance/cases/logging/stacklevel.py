# behaviour: logging.Logger.stacklevel-names-an-outer-call
# behaviour: logging.Logger.findcaller-gives-the-line-and-the-function
import logging
import sys

logging.basicConfig(stream=sys.stdout, level=logging.DEBUG, format="%(funcName)s|%(lineno)d|%(message)s")


def report(message, level):
    logging.info(message, stacklevel=level)


def outer():
    report("this call", 1)
    report("the caller", 2)
    report("the caller of the caller", 3)


outer()


def decorated(function):
    def wrapper(*args):
        logging.info("before %s", function.__name__, stacklevel=2)
        return function(*args)

    return wrapper


@decorated
def work():
    logging.info("working")


work()


class Named(logging.Logger):
    def notice(self, message):
        self._log(25, message, (), stacklevel=2)


logging.setLoggerClass(Named)


def use():
    logging.getLogger("named").notice("own method")
    print(logging.getLogger().findCaller()[1:])


use()
