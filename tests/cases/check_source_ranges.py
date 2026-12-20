import sys,traceback
def detail(fun):
    try: fun()
    except Exception as error:
        tb=error.__traceback__.tb_next
        code=tb.tb_frame.f_code
        print(code.co_name,code is fun.__code__,code.co_filename==__file__)
        pos=list(code.co_positions())[tb.tb_lasti//2]
        regions=list(code.co_lines())
        print(pos,any(a<=tb.tb_lasti<b and line==pos[0] for a,b,line in regions))
        item=traceback.extract_tb(error.__traceback__)[-1]
        print(item.lineno,item.end_lineno,item.colno,item.end_colno)
def lookup():
    汉字='a'; return 汉字 + 'x'[9]
def divide():
    return (100 /
            int('0'))
def loop():
    for item in int('42'):
        print(item)
for fn in [lookup,divide,loop]: detail(fn)
def capture():
    fr=sys._getframe()
    return fr.f_code is capture.__code__,fr.f_code.co_filename==__file__,fr.f_lineno>=fr.f_code.co_firstlineno
print(capture())

