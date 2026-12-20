from unittest.mock import AsyncMock, create_autospec, call, AsyncMock
import asyncio
class Service:
    async def fetch(self,item,*,limit=1): return item
async def go():
    client=create_autospec(Service,instance=True)
    print(isinstance(client,Service),isinstance(client.fetch,AsyncMock))
    client.fetch.return_value=6
    print(await client.fetch("ok",limit=5))
    client.fetch.assert_awaited_once_with("ok",limit=5)
    try: await client.fetch("hi",3)
    except TypeError: print("invalid")
    f=AsyncMock(side_effect=[1,2])
    print(await f(),await f(),f.await_args_list==[call(),call()])
asyncio.run(go())

