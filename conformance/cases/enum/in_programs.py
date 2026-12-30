# behaviour: enum.Enum.works-with-dataclasses-argparse-and-match
import argparse
from collections import Counter
from dataclasses import dataclass, field, replace
from enum import Enum


class State(Enum):
    PENDING = "pending"
    DONE = "done"


@dataclass(frozen=True)
class Job:
    name: str
    state: State = State.PENDING
    history: list = field(default_factory=list)


def label(job):
    match job:
        case Job(state=State.DONE):
            return "finished"
        case Job(name=name):
            return name


parser = argparse.ArgumentParser(prog="tool")
parser.add_argument("--state", type=State, default=State.DONE)
print(parser.parse_args([]), parser.parse_args(["--state", "pending"]).state)
job = Job("build")
print(job, replace(job, state=State.DONE), label(job), label(replace(job, state=State.DONE)))
print(Counter([State.DONE, State.DONE, State.PENDING]), {state: state.value for state in State}, sorted(State, key=lambda state: state.value))
try:
    parser.parse_args(["--state", "lost"])
except SystemExit as error:
    print(error.code)
