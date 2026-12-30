# behaviour: contextlib.contextmanager.raises-inside-the-generator
import contextlib


def run(manager, error=None):
    log = []
    try:
        with manager(log) as value:
            log.append(value)
            if error is not None:
                raise error
    except (ValueError, RuntimeError) as raised:
        log.append(f"{type(raised).__name__}: {raised}")
    print(log)


@contextlib.contextmanager
def plain(log):
    log.append("enter")
    yield 1
    log.append("after")


@contextlib.contextmanager
def catching(log):
    try:
        yield 2
    except ValueError as error:
        log.append(f"caught {error}")


@contextlib.contextmanager
def cleaning(log):
    try:
        yield 3
    finally:
        log.append("cleanup")


@contextlib.contextmanager
def replacing(log):
    try:
        yield 4
    except ValueError as error:
        raise RuntimeError(f"replaced {error}")


@contextlib.contextmanager
def twice(log):
    try:
        yield 5
    except ValueError as error:
        log.append(f"ignored {error}")
    yield 6


for manager in (plain, catching, cleaning, replacing, twice):
    run(manager)
    run(manager, ValueError("boom"))
