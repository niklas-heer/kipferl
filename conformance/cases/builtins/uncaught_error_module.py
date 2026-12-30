# behaviour: configparser.NoSectionError.names-its-module-in-a-traceback
# volatile: traceback
# known-failure: an uncaught error is shown without the module of its class
# known-signature: NoSectionError: No section: 'web'
import configparser

raise configparser.NoSectionError("web")
