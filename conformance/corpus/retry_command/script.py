#!/usr/bin/env python3
"""Run a command and retry it with exponential backoff until it succeeds.

Example:
    retry_command.py --attempts 5 --delay 0.5 -- curl -fsS https://example.com/health
"""

import argparse
import logging
import random
import shlex
import subprocess
import sys
import time
from collections.abc import Iterator
from dataclasses import dataclass

log = logging.getLogger("retry")


@dataclass(frozen=True)
class Policy:
    attempts: int
    delay: float
    factor: float
    max_delay: float
    jitter: float

    def delays(self) -> Iterator[float]:
        """Yield the pause before each attempt. The first attempt starts at once."""
        yield 0.0
        delay = self.delay
        for _ in range(self.attempts - 1):
            yield min(delay, self.max_delay) * (1 + random.uniform(0, self.jitter))
            delay *= self.factor


class CommandFailed(Exception):
    def __init__(self, reason: str, code: int) -> None:
        super().__init__(reason)
        self.code = code


def run_once(command: list[str], timeout: float | None, stop_codes: set[int]) -> str:
    try:
        done = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=timeout, text=True)
    except subprocess.TimeoutExpired:
        raise CommandFailed(f"timed out after {timeout:g}s", 124) from None
    if done.returncode == 0:
        return done.stdout
    if done.stderr:
        log.debug("stderr: %s", done.stderr.strip())
    if done.returncode in stop_codes:
        log.error("exit code %d means giving up", done.returncode)
        sys.exit(done.returncode)
    if done.returncode < 0:
        raise CommandFailed(f"killed by signal {-done.returncode}", 128 - done.returncode)
    raise CommandFailed(f"exit code {done.returncode}", done.returncode)


def retry(command: list[str], policy: Policy, timeout: float | None, stop_codes: set[int]) -> str:
    last: CommandFailed | None = None
    for attempt, pause in enumerate(policy.delays(), start=1):
        if pause:
            log.info("waiting before the next attempt")
            log.debug("pause: %.2fs", pause)
            time.sleep(pause)
        try:
            output = run_once(command, timeout, stop_codes)
        except CommandFailed as err:
            log.warning("attempt %d/%d failed: %s", attempt, policy.attempts, err)
            last = err
        else:
            log.info("attempt %d/%d succeeded", attempt, policy.attempts)
            return output
    assert last is not None
    raise last


def positive(text: str) -> int:
    if (value := int(text)) < 1:
        raise argparse.ArgumentTypeError("must be at least 1")
    return value


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--attempts", type=positive, default=3)
    parser.add_argument("--delay", type=float, default=1.0)
    parser.add_argument("--factor", type=float, default=2.0)
    parser.add_argument("--max-delay", type=float, default=60.0)
    parser.add_argument("--jitter", type=float, default=0.1)
    parser.add_argument("--timeout", type=float)
    parser.add_argument("--stop-on", type=int, action="append", default=[], metavar="CODE")
    parser.add_argument("-v", "--verbose", action="count", default=0)
    parser.add_argument("command", nargs=argparse.REMAINDER)
    args = parser.parse_args()

    level = [logging.WARNING, logging.INFO, logging.DEBUG][min(args.verbose, 2)]
    logging.basicConfig(level=level, format="%(levelname)s %(name)s: %(message)s")
    command = args.command[1:] if args.command[:1] == ["--"] else args.command
    if not command:
        parser.error("no command given")

    policy = Policy(args.attempts, args.delay, args.factor, args.max_delay, args.jitter)
    log.info("running %s", shlex.join(command))
    try:
        sys.stdout.write(retry(command, policy, args.timeout, set(args.stop_on)))
    except CommandFailed as err:
        log.error("giving up: %s", err)
        return err.code
    except FileNotFoundError:
        log.error("command not found: %s", command[0])
        return 127
    return 0


if __name__ == "__main__":
    sys.exit(main())
