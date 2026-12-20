import multiprocessing as mp
from multiprocessing.sharedctypes import copy, synchronized
ctx=mp.get_context('fork')
def worker(i,total,arr,tag,letter):
    for n in range(40):
        with total.get_lock():
            total.value += n
    arr[i] = i*i - 8
    if i == 0:
        tag.value = b'child'
        letter.value = '中'

if __name__=='__main__':
    value = ctx.Value('q', 1)
    a = ctx.Array('i', [100]*4)
    tag = ctx.Array('c', 9)
    letter = ctx.RawValue('u','A')
    jobs = [ctx.Process(target=worker,args=(i,value,a,tag,letter)) for i in range(4)]
    for p in jobs: p.start()
    for p in jobs: p.join(5)
    print([p.exitcode for p in jobs],value.value,a[:],tag.raw,letter.value)
    print(a[::-1], a[-1])
    b = ctx.Array('B', [1, 257, -1], lock=False)
    saved = copy(b)
    b[::2] = [6,7]
    print(b[:],saved[:],synchronized(b)[:])
    print(ctx.Value('b', 255).value,ctx.Value('d',2.5).value)
    print(ctx.RawArray('u','你好\0x').value)
    tag.raw = b'T'
    print(tag.value)
