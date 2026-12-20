from xml.parsers import expat
from xml.etree import ElementTree as ET
source='''<?xml version="1.0"?>
<!DOCTYPE doc [
    <!ELEMENT doc (#PCDATA)>
    <!ENTITY city "北京">
    <!ATTLIST doc lang CDATA "zh">
]>
<doc>A &city; &amp; B<![CDATA[test]]></doc>'''
print(ET.fromstring(source).attrib,ET.fromstring(source).text)
p=expat.ParserCreate()
p.ordered_attributes=True
p.buffer_text=True
p.XmlDeclHandler=lambda *args:print('decl',args)
p.ElementDeclHandler=lambda *args:print('element',args)
p.EntityDeclHandler=lambda *args:print('entity',args)
p.AttlistDeclHandler=lambda *args:print('attr',args)
p.StartElementHandler=lambda name,attrs:print('start',name,attrs,p.CurrentLineNumber,p.CurrentColumnNumber)
p.CharacterDataHandler=lambda text:print('data',text)
p.StartCdataSectionHandler=lambda:print('cdata')
p.EndCdataSectionHandler=lambda:print('done')
p.EndElementHandler=lambda name:print('end',name)
print(p.Parse(source,True))
print(expat.ErrorString(7),expat.errors.codes[expat.errors.XML_ERROR_UNCLOSED_TOKEN])

