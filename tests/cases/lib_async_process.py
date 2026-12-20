import asyncio
from asyncio.subprocess import PIPE,STDOUT
async def main():
    process = await asyncio.create_subprocess_exec('/bin/cat',stdin=PIPE,stdout=PIPE,stderr=PIPE)
    data=bytes(range(256))*1030
    out,err=await process.communicate(data)
    print(out==data,len(out),err,process.returncode,await process.wait())
    p=await asyncio.create_subprocess_shell("printf 'hi'; printf 'error' >&2; exit 4",stdout=PIPE,stderr=STDOUT)
    print(await p.communicate(),p.returncode)
    try: await asyncio.create_subprocess_exec('./absent-in-test')
    except FileNotFoundError as exc:print(type(exc).__name__)
asyncio.run(main())
