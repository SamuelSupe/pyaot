import http.server, http.client
class Echo(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        data=self.rfile.read(int(self.headers['Content-Length']))
        reply=(self.path+' '+self.headers.get('X-Word')+' ').encode()+data.upper()
        self.send_response(201)
        self.send_header('Content-Type','text/plain; charset=utf-8')
        self.send_header('Content-Length',str(len(reply)))
        self.end_headers()
        self.wfile.write(reply)
    def log_message(self,fmt,*args):pass
with http.server.HTTPServer(('127.0.0.1',0), Echo) as s:
    s.timeout=3
    c=http.client.HTTPConnection(*s.server_address,timeout=3)
    try:
        c.request('POST','/hello?q=1',b'hi',{'X-Word':'world'})
        s.handle_request()
        response=c.getresponse()
        print(response.status,response.reason,response.getheader('content-type'),response.read())
    finally:c.close()

