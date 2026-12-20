import http.client, io
class FakeSocket:
    def makefile(self, *args): return io.BytesIO(self.body)
sock=FakeSocket()
sock.body=(b'HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\n'
           b'Server: Toy\r\nTransfer-Encoding: chunked\r\nContent-Type: text/html; charset=utf-8\r\n\r\n'
           b'4\r\nWiki\r\n5\r\npedia\r\n0\r\nX-End: yes\r\n\r\n')
with http.client.HTTPResponse(sock) as resp:
    resp.begin()
    print(resp.version,resp.status,resp.getheader("Server"))
    print(resp.headers.get_content_type(),resp.headers.get_content_charset())
    data=bytearray(3)
    print(resp.readinto(data),data,resp.read(),resp.isclosed())
from http import HTTPStatus, HTTPMethod
print(HTTPStatus.OK,HTTPStatus.NOT_FOUND.is_client_error,HTTPMethod.POST.value)

