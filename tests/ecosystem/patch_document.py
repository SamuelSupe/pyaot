import jsonpatch
from jsonpointer import resolve_pointer, set_pointer
data={"a/b":{"~key":[1,2]}, "name":"old"}
operations=[{"op":"test","path":"/a~1b/~0key/0","value":1},
            {"op":"add","path":"/a~1b/~0key/-","value":3},
            {"op":"replace","path":"/name","value":"new"},
            {"op":"copy","from":"/a~1b/~0key","path":"/other"}]
updated = jsonpatch.apply_patch(data, operations)
print(resolve_pointer(updated, '/a~1b/~0key'), updated['other'],data['name'])
print(jsonpatch.make_patch(data,updated).apply(data)==updated)
set_pointer(updated, "/other/1",42)
print(updated['other'],updated['a/b'])
try:
    jsonpatch.apply_patch(data,[{"op":"remove","path":"/missing"}])
except jsonpatch.JsonPatchConflict:
    print('conflict')
