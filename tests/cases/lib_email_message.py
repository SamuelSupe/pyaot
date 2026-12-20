from email.message import EmailMessage
from email import policy, message_from_bytes
from email.headerregistry import Address
message=EmailMessage()
message["Subject"]="汇总 😀"
message["From"]=Address("邮递员","post","example.org")
message["To"]="user@example.net"
message.set_content('hello\n你好\n')
message.add_alternative('<p>hello</p>',subtype='html')
message.add_attachment(b'\x00\xfe\xff',maintype='application',subtype='octet-stream',filename='测试.dat')
raw=message.as_bytes(policy=policy.SMTP)
print(raw.startswith(b'Subject:'),b'\r\n' in raw)
doc=message_from_bytes(raw, policy=policy.default)
print(doc["Subject"],doc['From'].addresses[0].addr_spec, doc['To'])
print([x.get_content_type() for x in doc.walk()])
print(doc.get_body(preferencelist=('plain',)).get_content().strip().splitlines())
print([(x.get_filename(),x.get_content()) for x in doc.iter_attachments()])

