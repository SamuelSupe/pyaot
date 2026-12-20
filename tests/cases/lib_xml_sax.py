import xml.sax
from xml.sax.saxutils import XMLGenerator, escape,unescape,quoteattr
from io import StringIO
class Handler(xml.sax.ContentHandler):
    def startElement(self,name,attrs):print('open',name,dict(attrs))
    def characters(self,text):
        if text.strip():print('data',text)
    def endElement(self,name):print('close',name)
xml.sax.parseString('<doc><i id="2">hello</i></doc>',Handler())
s=StringIO()
xml.sax.parseString('<x>Hi &amp; 中</x>',XMLGenerator(s,encoding='utf-8'))
print(s.getvalue())
print(quoteattr('a"b'),unescape(escape('<&>')))

