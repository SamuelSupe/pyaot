import tomli_w, tomllib, datetime, io
data={'title':'试验','table':{'items':[1,2,3],'ok':True,'empty':[]},'a b':{'time':datetime.date(2025,1,1)},'text':'a\nb'}
txt=tomli_w.dumps(data)
print(txt.strip(),tomllib.loads(txt)==data)
stream=io.BytesIO()
tomli_w.dump(data,stream)
print(stream.getvalue()==txt.encode())
