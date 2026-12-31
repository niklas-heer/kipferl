# behaviour: logging.Logger.debug.is-silent-above-its-level
# behaviour: logging.Logger.info.fills-in-its-arguments
# behaviour: logging.Logger.warning.is-shown-by-default
# behaviour: logging.Logger.error.goes-to-the-handlers
# behaviour: logging.DEBUG.is-the-lowest-level
# behaviour: logging.INFO.hides-debug-messages
# behaviour: logging.WARNING.hides-info-messages
import logging
import sys

plain = logging.getLogger("plain")
plain.info("not shown")
plain.warning("shown by default %d", 1)
logging.basicConfig(level=logging.DEBUG, stream=sys.stdout, format="%(levelname)s:%(name)s:%(message)s")
log = logging.getLogger("tool")
for level in (logging.DEBUG, logging.INFO, logging.WARNING):
    log.setLevel(level)
    print(level, logging.getLevelName(level), log.isEnabledFor(logging.INFO))
    log.debug("debug %s", [1])
    log.info("info %s and %r", "a", "b")
    log.warning("warning %(key)s", {"key": 5})
    log.error("error without arguments 100%")
log.info("%d files", 3)
log.error("part %s", ("a", "b"))
