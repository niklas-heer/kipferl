# behaviour: runtime.imports.folder-without-init-file
# modes: raw
# file: plain/inner.py "WHERE = 'inner'\n"
# known-failure: a folder without __init__.py is not a package
# known-signature: ModuleNotFoundError: No module named 'plain'
# known-about: syntax.Import
import plain.inner

print(plain.inner.WHERE)
