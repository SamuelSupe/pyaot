import io,tokenize,linecache,traceback
path='sample.py'
with open(path,'wb') as f:
    f.write(b'# coding: latin-1\nx = "\xe9"\nprint(x)')
with tokenize.open(path) as f:
    print(f.mode,repr(f.read()))
print(repr(linecache.getline(path,2)),repr(linecache.getline(path,3)))
print(linecache.getline('no-such-file.py',77)=='')
linecache.clearcache()

