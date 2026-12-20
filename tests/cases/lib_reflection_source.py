import inspect, linecache, sys

def identity(fn):
    return fn

# top comment
@identity
def operation(x: int):
    "doc"
    return x + 123

class Sample:
    def run(self):
        return operation(4)

text = "import inspect, linecache, sys\n\ndef identity(fn):\n    return fn\n\n# top comment\n@identity\ndef operation(x: int):\n    \"doc\"\n    return x + 123\n\nclass Sample:\n    def run(self):\n        return operation(4)\n"
name = operation.__code__.co_filename
linecache.cache[name] = (len(text),None,text.splitlines(True),name)
for item in (operation, operation.__code__, Sample, Sample().run):
    print(inspect.getsourcelines(item)[1], repr(inspect.getsource(item)))
print(inspect.getcomments(operation))
print(inspect.getsourcefile(operation) == name, inspect.getdoc(operation), inspect.getmodule(Sample).__name__)
print(inspect.getmodulename('x/y/z.py'))

