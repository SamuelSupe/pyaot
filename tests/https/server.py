"""Single-process HTTPS test server, bound only to the loopback adapter."""
import json
import ssl
from http.server import HTTPSServer, BaseHTTPRequestHandler


class Handler(BaseHTTPRequestHandler):
    def log_message(self, fmt, *args):
        pass

    def do_GET(self):
        if self.path == "/stop":
            self.server.stopping = True
        self.respond(None)

    def do_POST(self):
        length = int(self.headers["Content-Length"])
        self.respond(json.loads(self.rfile.read(length)))

    def respond(self, data):
        reply = json.dumps({"url": self.path, "method": self.command, "data": data,
                            "transport": isinstance(self.connection, ssl.SSLSocket)},
                           ensure_ascii=False).encode("utf-8")
        self.send_response(200)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(reply)))
        self.end_headers()
        self.wfile.write(reply)


with HTTPSServer(("127.0.0.1", 0), Handler, certfile="certdata/keycert3.pem") as server:
    server.timeout = 8
    server.stopping = False
    print(server.server_address[1], flush=True)
    while not server.stopping:
        server.handle_request()
