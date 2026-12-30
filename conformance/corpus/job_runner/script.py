#!/usr/bin/env python3
"""Run shell jobs from a TOML file concurrently, respecting dependencies.

    [jobs.build]
    run = "make"

    [jobs.test]
    run = "make test"
    needs = ["build"]
    timeout = 60
"""

from __future__ import annotations

import argparse
import asyncio
import sys
import tomllib
from dataclasses import dataclass, field
from enum import Enum
from graphlib import CycleError, TopologicalSorter
from pathlib import Path


class State(Enum):
    PENDING = "pending"
    OK = "ok"
    FAILED = "failed"
    TIMEOUT = "timeout"
    SKIPPED = "skipped"


@dataclass
class Job:
    name: str
    run: str
    needs: list[str] = field(default_factory=list)
    timeout: float | None = None
    env: dict[str, str] = field(default_factory=dict)
    state: State = State.PENDING
    output: str = ""
    done: asyncio.Event = field(default_factory=asyncio.Event, repr=False)


class Runner:
    def __init__(self, jobs: dict[str, Job], limit: int) -> None:
        self.jobs = jobs
        self.slots = asyncio.Semaphore(limit)
        self.active = 0
        self.peak = 0

    async def execute(self, job: Job) -> None:
        async with self.slots:
            self.active += 1
            self.peak = max(self.peak, self.active)
            process = await asyncio.create_subprocess_shell(
                job.run, stdout=asyncio.subprocess.PIPE, stderr=asyncio.subprocess.STDOUT, start_new_session=True
            )
            try:
                async with asyncio.timeout(job.timeout):
                    output, _ = await process.communicate()
            except TimeoutError:
                process.kill()
                await process.wait()
                job.state = State.TIMEOUT
            else:
                job.output = output.decode(errors="replace")
                job.state = State.OK if process.returncode == 0 else State.FAILED
            finally:
                self.active -= 1

    async def run_job(self, job: Job) -> None:
        try:
            await asyncio.gather(*(self.jobs[name].done.wait() for name in job.needs))
            if any(self.jobs[name].state is not State.OK for name in job.needs):
                job.state = State.SKIPPED
                return
            await self.execute(job)
        finally:
            job.done.set()

    async def run(self) -> None:
        async with asyncio.TaskGroup() as group:
            for job in self.jobs.values():
                group.create_task(self.run_job(job), name=job.name)


def load(path: Path) -> dict[str, Job]:
    with path.open("rb") as f:
        data = tomllib.load(f)
    jobs = {name: Job(name=name, **spec) for name, spec in data.get("jobs", {}).items()}
    for job in jobs.values():
        if unknown := set(job.needs) - jobs.keys():
            raise ValueError(f"{job.name} needs unknown job {', '.join(sorted(unknown))}")
    return jobs


async def amain(args: argparse.Namespace) -> int:
    jobs = load(args.file)
    order = list(TopologicalSorter({name: job.needs for name, job in jobs.items()}).static_order())
    if args.dry_run:
        print(" -> ".join(order))
        return 0
    runner = Runner(jobs, args.parallel)
    await runner.run()
    for job in jobs.values():
        print(f"[{job.state.value:^7}] {job.name}")
        for line in job.output.splitlines():
            print(f"    {line}")
    failed = [job.name for job in jobs.values() if job.state is not State.OK]
    print(f"{len(jobs) - len(failed)}/{len(jobs)} jobs succeeded")
    return 1 if failed else 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("file", type=Path)
    parser.add_argument("-p", "--parallel", type=int, default=4)
    parser.add_argument("-n", "--dry-run", action="store_true", help="only print the order")
    args = parser.parse_args()
    try:
        return asyncio.run(amain(args))
    except CycleError as err:
        print(f"error: dependency cycle: {' -> '.join(err.args[1])}", file=sys.stderr)
    except (OSError, ValueError, TypeError) as err:
        print(f"error: {err}", file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main())
