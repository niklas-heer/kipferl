# behaviour: syntax.AsyncFunctionDef.runs-until-it-returns
# known-failure: async def is not supported
# known-signature: SyntaxError: 'async def' is not supported by Kipferl yet
import asyncio


async def add(a, b):
    await asyncio.sleep(0)
    return a + b


async def main():
    print(await add(1, 2))
    print(await asyncio.gather(add(3, 4), add(5, 6)))


asyncio.run(main())
