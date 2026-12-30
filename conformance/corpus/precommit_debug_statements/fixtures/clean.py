"""A module without debugger calls."""
import os


def breakpoint_count(items):
    return len(items) + len(os.sep)
