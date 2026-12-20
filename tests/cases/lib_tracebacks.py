import traceback as tb, sys, io
def leaf(v):
    message = 'bar'
    raise ValueError(v)
def caller(v):
    try:
        leaf(v)
    except ValueError as e:
        e.add_note('note')
        raise RuntimeError('outer') from e

def show(exc):
    chain = tb.TracebackException.from_exception(exc, capture_locals=True)
    cause=exc.__cause__
    print(list(chain.format_exception_only()))
    print([(s.name,s.lineno) for s in tb.extract_tb(cause.__traceback__)])
    for f,line in tb.walk_tb(cause.__traceback__):
        print(f.f_code.co_name,line,f.f_locals.get('message'))
    seq=chain.__cause__.stack
    print(seq[-1].locals.get('message'),seq[-1].locals['v'])
    text=tb.format_exc()
    print('ValueError: bad' in text,'note' in text,'direct cause' in text,text.splitlines()[-1])
    print('ValueError' in ''.join(tb.format_exception(exc,chain=False)))
    out=io.StringIO()
    tb.print_exception(exc,file=out,limit=0)
    print(out.getvalue().splitlines())
    print([s.name for s in tb.extract_stack(limit=2)])
    tb.clear_frames(cause.__traceback__)
    print(cause.__traceback__.tb_next.tb_frame.f_locals)
try: caller('bad')
except Exception as ex: show(ex)
print(repr(tb.format_exc()))
print(tb.format_exception_only(KeyError('k')))
print(list(tb.TracebackException.from_exception(ExceptionGroup('mix',[TypeError('x'),ValueError('y')])).format_exception_only(show_group=True)))

