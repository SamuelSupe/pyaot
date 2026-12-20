from xml.etree.ElementTree import XMLPullParser, iterparse, XMLParser,TreeBuilder,fromstring,tostring
import io
p=XMLPullParser(('start','end','start-ns','end-ns','comment','pi'))
doc=b'<r xmlns:p="urn:q"><p:x/><?go now?><!--c--><a>z</a></r>'
for s in [doc[:9],doc[9:23],doc[23:35],doc[35:]]:
    p.feed(s)
    p.flush()
    for event, value in p.read_events():
        if event.endswith('ns'): print(event,value)
        elif event in ('comment','pi'): print(event,value.text)
        else:print(event,value.tag)
print(p.close())
it=iterparse(io.BytesIO(doc))
print([(event,el.tag) for event,el in it])
print(it.root.tag)
parser=XMLParser(target=TreeBuilder(insert_comments=True,insert_pis=True))
print(tostring(fromstring(doc,parser=parser), encoding="unicode"))

