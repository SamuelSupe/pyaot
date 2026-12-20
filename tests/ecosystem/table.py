from tabulate import tabulate
rows=[['服务','ok',4],['支付','failed',2],['test','ok',3]]
for kind in ['github','simple','grid','plain']:
    print(tabulate(rows,headers=['name','state','n'],tablefmt=kind))
print(tabulate([{'a':1.75,'b':True},{'a':2.5,'b':False}],headers='keys',floatfmt='.1f'))
