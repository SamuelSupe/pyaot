import email, email.utils
from email.header import Header, decode_header, make_header
from email.mime.text import MIMEText
from email.mime.multipart import MIMEMultipart
from email.mime.application import MIMEApplication
part=MIMEMultipart('related',boundary='abc123')
part['Subject']=Header('Café 中文', 'utf-8')
part.attach(MIMEText("中文 body",_charset='utf-8'))
part.attach(MIMEApplication(b"\x00abc"))
data=part.as_bytes()
decoded=email.message_from_bytes(data)
print(str(make_header(decode_header(decoded['Subject']))))
print([p.get_payload(decode=True) for p in decoded.get_payload()])
print(email.utils.parsedate_to_datetime('Wed, 02 Oct 2002 08:00:00 +0200').isoformat())
print(email.utils.formatdate(0,usegmt=True))
print(email.utils.getaddresses(['a <a@example.org>', 'b@example.org, c@test.org']))

