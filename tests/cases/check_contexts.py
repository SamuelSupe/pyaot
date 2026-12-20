from contextlib import contextmanager, ExitStack, suppress, asynccontextmanager
import asyncio

@contextmanager
def manager(x):
    print('enter', x)
    try:
        yield x
    except KeyError as e:
        print('catch', e)
    finally:
        print('leave', x)
with ExitStack() as stack:
    stack.enter_context(manager(1))
    stack.callback(print, 'callback')
    stack.enter_context(manager(2))
    raise KeyError('missing')
with suppress(ValueError):
    int('bad')
@asynccontextmanager
async def resource():
    try:
        yield 'hello'
    finally:
        await asyncio.sleep(0)
        print('finished')

async def main():
    async with resource() as msg:
        print(msg)
asyncio.run(main())
