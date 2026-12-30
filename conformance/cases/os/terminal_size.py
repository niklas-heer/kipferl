# behaviour: os.get_terminal_size.fails-without-a-terminal
import os

try:
    os.get_terminal_size(1)
except OSError as error:
    print(type(error).__name__)
print(os.terminal_size((80, 24)), os.terminal_size((80, 24)).columns)
