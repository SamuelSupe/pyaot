import asyncio
seen=[]
async def resource():
    try:
        yield 5
        yield 8
    finally:
        await asyncio.sleep(0)
        seen.append("closed")
async def main():
    gen=resource()
    print(await anext(gen))
    return gen
ref=asyncio.run(main())
print(seen)
async def verify():
    try: await anext(ref)
    except StopAsyncIteration: print("exhausted")
asyncio.run(verify())
