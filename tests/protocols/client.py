"""Exercise real standard-library clients against the loopback peers."""
import ftplib
import imaplib
import poplib
import smtplib
import socket
import sys
import urllib.request
import xmlrpc.client

host = '127.0.0.1'
smtp, pop, imap, ftp, rpc, wsgi = map(int, sys.argv[1:])
socket.setdefaulttimeout(8)

with smtplib.SMTP(host, smtp, local_hostname='loopback') as mail:
    result = mail.sendmail('sender@example.invalid', ['recipient@example.invalid'],
                           'Subject: roundtrip\n\n.dot\npayload\n')
    print('smtp', result, mail.has_extn('8bitmime'))

mailbox = poplib.POP3(host, pop)
try:
    print('pop3', mailbox.stat(), mailbox.retr(1)[1])
finally:
    mailbox.quit()

with imaplib.IMAP4(host, imap) as inbox:
    print('imap', inbox.select('INBOX', readonly=True), inbox.search(None, 'ALL'))
    print('literal', inbox.fetch('1', '(RFC822)'))

with ftplib.FTP() as session:
    session.connect(host, ftp)
    session.login()
    data = bytearray()
    done = session.retrbinary('RETR sample.bin', data.extend, blocksize=31)
    if data != bytes(range(256)) + b'\0end':
        raise ValueError('binary transfer mismatch')
    print('ftp', done, len(data), data[-5:])

with xmlrpc.client.ServerProxy(f'http://{host}:{rpc}', allow_none=True,
                               use_builtin_types=True) as remote:
    print('xmlrpc', remote.echo('中文', b'\0\xff', {'ok': True}, None))

with urllib.request.urlopen(f'http://{host}:{wsgi}/echo', data=b'raw\x00\xff') as result:
    print('wsgi', result.status, result.headers.get_content_type(), result.read())
