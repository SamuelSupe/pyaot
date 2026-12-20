import asyncio
async def identity(x):
    await asyncio.sleep(0)
    return x
async def items():
    for n in range(3):
        yield n
def lazy():
    return (await identity(i) for i in range(4))
async def main():
    print([await identity(n) for n in range(3)])
    print([x for x in range(6) if await identity(x%2)])
    print([[i async for i in items()] for _ in [0,1]])
    print({await identity(n): await identity(n+1) for n in range(2)})
    print(sorted({await identity(n) for n in range(3)}))
    print([k async for k in lazy()])
    print([x for i in range(2) for x in await identity([i])])
    print([n for n in await identity([6, 7])])
asyncio.run(main())
