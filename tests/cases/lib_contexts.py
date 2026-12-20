from contextvars import Context, ContextVar, Token, copy_context
import asyncio
name = ContextVar("name", default="outer")
first = name.set("here")
ctx = copy_context()
print(first.var is name, first.old_value is Token.MISSING, ctx[name], len(ctx))
ctx.run(name.set, "then")
print(ctx.run(name.get), name.get(), Context().run(name.get))
try:
    ctx.run(name.reset, first)
except ValueError:
    print("different context")
name.reset(first)
try:
    name.reset(first)
except RuntimeError:
    print("token used")
with name.set("parent"):
    async def work(label):
        before = name.get()
        with name.set(label):
            await asyncio.sleep(0)
            return before, name.get()
    async def main():
        tasks = [asyncio.create_task(work(tag)) for tag in ("a", "b")]
        name.set("other")
        print(await asyncio.gather(*tasks), name.get())
    asyncio.run(main())
    print(name.get())
print(name.get())
