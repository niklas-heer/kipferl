# behaviour: pickle.dumps.keeps-the-class-of-constants
# known-failure: re.I and signal.SIGINT are plain integers
# known-signature: stdout line 1: expected 're.IGNORECASE', got '2'
# known-about: re.I,re.M,signal.SIGINT
# known-when: the program prints the value or reads its name
import pickle
import re
import signal

for constant in [re.I, re.I | re.M, signal.SIGINT]:
    print(repr(pickle.loads(pickle.dumps(constant))))
