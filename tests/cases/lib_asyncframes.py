import sys, asyncio, warnings, gc
async def task():
    return 9
def create(): return task()
old = sys.get_coroutine_origin_tracking_depth()
try:
    sys.set_coroutine_origin_tracking_depth(2)
    c = create()
    print([entry[2] for entry in c.cr_origin])
    c.close()
finally:
    sys.set_coroutine_origin_tracking_depth(old)
with warnings.catch_warnings(record=True) as events:
    warnings.simplefilter("always")
    c = task()
    del c
    gc.collect()
    print([(w.category.__name__, "never awaited" in str(w.message)) for w in events])

async def pause():
    await asyncio.sleep(0)
    return 4
async def main():
    t = asyncio.create_task(pause())
    await asyncio.sleep(0)
    print([f.f_code.co_name for f in t.get_stack(limit=1)])
    print(await t, t.get_stack())
    try:
        async for x in [1, 2]: print(x)
    except TypeError as e:
        print(str(e))
asyncio.run(main())

