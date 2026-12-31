import asyncio
import sys


async def ping(host):
    command = ["ping", "-c", "1", host]
    process = await asyncio.create_subprocess_exec(*command)
    await process.wait()


async def main():
    await asyncio.gather(*(ping(host) for host in sys.argv[1:]))


asyncio.run(main())
