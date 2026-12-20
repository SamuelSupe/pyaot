import asyncio

events = []
class Hook:
    def __init__(self, name):
        self.name = name
    def __get__(self, obj, owner):
        events.append('lookup:' + self.name)
        def invoke(*args):
            events.append('call:' + self.name)
            if self.name == 'enter':
                owner.__exit__ = lambda *args: events.append('new exit')
                return 12
        return invoke

class Guard:
    __enter__ = Hook('enter')
    __exit__ = Hook('exit')

with Guard() as value:
    print(value)
print(events)
class Partial:
    __aenter__ = Hook('unused')
    __aexit__ = None

try:
    with Partial():
        pass
except TypeError as exc:
    print(exc)
print(events)

class Reader:
    async def __aenter__(self):
        return 8
    async def __aexit__(self, *args):
        return False

try:
    with Reader():
        pass
except TypeError as exc:
    print(exc)

async def main():
    try:
        async with Guard():
            pass
    except TypeError as exc:
        print(exc)
    async with Reader() as v:
        print(v)

asyncio.run(main())
