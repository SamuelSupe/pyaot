from xml.dom import minidom,getDOMImplementation
import io
doc=minidom.parseString('<root xmlns:x="urn:x" kind="demo"><x:item a="1">A&amp;B</x:item><!--test--></root>')
print(doc.documentElement.tagName,doc.documentElement.getAttribute("kind"))
node=doc.getElementsByTagNameNS("urn:x","item")[0]
print(node.namespaceURI,node.prefix,node.localName,node.firstChild.data)
n=doc.createElement('item')
n.setAttribute('x','y')
n.appendChild(doc.createTextNode('中文'))
doc.documentElement.appendChild(n)
print(doc.toxml())
new=getDOMImplementation().createDocument(None,'copy',None)
new.documentElement.appendChild(new.importNode(n,True))
print(new.toxml(encoding='utf-8'))
doc.unlink()

