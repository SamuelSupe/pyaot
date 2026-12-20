from xml.etree import ElementTree as ET
import io
source = b'<?xml version="1.0"?><root xmlns:t="urn:test"><t:item a="1">alpha &amp; beta</t:item><t:item a="2">two<sub/>tail</t:item></root>'
root=ET.fromstring(source)
ns={'t':'urn:test'}
print(root.tag,[n.attrib for n in root.findall('t:item', ns)])
print([e.tag for e in root.iter()],list(root.itertext()))
print(root.findtext(".//t:item[@a='1']",namespaces=ns))
print(root.find('.//{*}item[2]') is root[1])
ET.register_namespace("t","urn:test")
ET.SubElement(root,'new',{'id':'3'}).text='中文'
print(ET.tostring(root,encoding='unicode'))
print(ET.canonicalize(ET.tostring(root)))
buf=io.BytesIO()
ET.ElementTree(root).write(buf,encoding='utf-8',xml_declaration=True)
print(ET.parse(io.BytesIO(buf.getvalue())).getroot()[-1].text)
for raw in [b'<r>',b'<r></x>',b'<r>&thing;</r>',b'<a x="1" x="2"/>', b'<r><test:x/></r>']:
    try:ET.fromstring(raw)
    except ET.ParseError as e:print(e.code,e.position,str(e))

