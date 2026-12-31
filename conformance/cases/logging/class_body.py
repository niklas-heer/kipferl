# behaviour: logging.info.names-the-class-for-a-call-in-its-body
# known-failure: funcName is <module> for a call in a class body, CPython gives the name of the class
# known-signature: stdout line 1: expected 'Settings|class body', got '<module>|class body'
# known-when: a log call stands directly in a class body, and the log format or a handler of yours uses funcName
import logging
import sys

logging.basicConfig(stream=sys.stdout, level=logging.INFO, format="%(funcName)s|%(message)s")


class Settings:
    logging.info("class body")
