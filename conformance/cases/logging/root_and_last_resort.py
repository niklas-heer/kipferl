# behaviour: logging.warning.uses-the-root-format-after-the-first-call
import logging

logger = logging.getLogger("output")
logger.setLevel(logging.ERROR)
logger.info("hidden")
logger.error("visible")
logging.warning("root %s and %d", "text", 5)
logger.error("again")
logging.info("hidden")
logging.critical("last")
print(logger, logging.getLogger(), logging.getLogger() is logging.root, logger.getEffectiveLevel(), logger.isEnabledFor(30))
