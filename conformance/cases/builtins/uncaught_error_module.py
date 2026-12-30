# behaviour: configparser.NoSectionError.names-its-module-in-a-traceback
# volatile: traceback
import configparser

raise configparser.NoSectionError("web")
