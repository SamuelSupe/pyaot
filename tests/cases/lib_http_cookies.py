from http.cookies import SimpleCookie
from http.cookiejar import CookieJar
from urllib.request import Request
from email import message_from_string
c=SimpleCookie()
c['key']='a b,c'
c['key']['samesite']='Lax'
c['key']['path']='/'
print(c.output())
c.load('foo=123; bar="a b"')
print(c['bar'].value,c['foo'].coded_value)
class Resp:
    def info(self):return message_from_string("Set-Cookie: token=abc; Path=/api; HttpOnly\n")
jar=CookieJar()
req=Request('http://example.com/api/select',headers={'X-Test':'1'})
jar.extract_cookies(Resp(),req)
for uri in ['http://example.com/api/all','http://example.com/private','http://example.org/api']:
    r=Request(uri)
    jar.add_cookie_header(r)
    print(r.get_header('Cookie'))

