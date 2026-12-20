"""One loopback conversation per protocol. No threads or external services."""
import socket
import socketserver
from contextlib import ExitStack
from wsgiref.simple_server import make_server, WSGIRequestHandler
from xmlrpc.server import SimpleXMLRPCServer

ADDRESS = ('127.0.0.1', 0)


class Peer(socketserver.StreamRequestHandler):
    timeout = 8

    def line(self):
        data = self.rfile.readline(8192)
        if not data.endswith(b'\r\n'):
            raise ValueError(f'incomplete command {data!r}')
        return data[:-2]

    def expect(self, expected):
        command = self.line()
        if command != expected:
            raise ValueError((command, expected))

    def reply(self, message):
        self.wfile.write(message + b'\r\n')


class SMTP(Peer):
    def handle(self):
        self.reply(b'220 localhost ready')
        self.expect(b'ehlo loopback')
        self.reply(b'250-localhost\r\n250 8BITMIME')
        self.expect(b'mail from:<sender@example.invalid>')
        self.reply(b'250 ok')
        self.expect(b'rcpt to:<recipient@example.invalid>')
        self.reply(b'250 ok')
        self.expect(b'data')
        self.reply(b'354 continue')
        for line in [b'Subject: roundtrip', b'', b'..dot', b'payload', b'.']:
            self.expect(line)
        self.reply(b'250 stored')
        self.expect(b'QUIT')
        self.reply(b'221 done')


class POP(Peer):
    def handle(self):
        self.reply(b'+OK localhost ready')
        self.expect(b'STAT')
        self.reply(b'+OK 1 16')
        self.expect(b'RETR 1')
        self.reply(b'+OK follows\r\n..dot\r\npayload\r\n.')
        self.expect(b'QUIT')
        self.reply(b'+OK bye')


class IMAP(Peer):
    def handle(self):
        self.reply(b'* PREAUTH local fixture')
        for query, response in (
            (b'CAPABILITY', b'* CAPABILITY IMAP4rev1'),
            (b'EXAMINE INBOX', b'* 1 EXISTS'),
            (b'SEARCH ALL', b'* SEARCH 1'),
            (b'FETCH 1 (RFC822)', b'* 1 FETCH (RFC822 {5}\r\nhello)'),
            (b'LOGOUT', b'* BYE closing'),
        ):
            tag, command = self.line().split(b' ', 1)
            if command != query:
                raise ValueError((query, command))
            self.reply(response)
            if query != b'LOGOUT':
                self.reply(tag + b' OK completed')


class FTP(Peer):
    def handle(self):
        self.reply(b'220 local storage')
        self.expect(b'USER anonymous')
        self.reply(b'230 welcome')
        self.expect(b'TYPE I')
        self.reply(b'200 binary')
        self.expect(b'PASV')
        with socket.create_server(ADDRESS) as data:
            data.settimeout(8)
            high, low = divmod(data.getsockname()[1], 256)
            self.reply(f'227 Entering Passive Mode (127,0,0,1,{high},{low})'.encode())
            self.expect(b'RETR sample.bin')
            self.reply(b'150 opening')
            with data.accept()[0] as conn:
                conn.sendall(bytes(range(256)) + b'\0end')
        self.reply(b'226 complete')
        self.expect(b'QUIT')
        self.reply(b'221 closing')


class QuietRequest(WSGIRequestHandler):
    def log_message(self, *args):
        pass


def application(env, respond):
    payload = env['wsgi.input'].read(int(env['CONTENT_LENGTH']))
    respond('200 OK', [('Content-Type', 'application/octet-stream')])
    return [env['PATH_INFO'].encode(), b':', payload]


with ExitStack() as stack:
    peers = [stack.enter_context(socketserver.TCPServer(ADDRESS, handler))
             for handler in (SMTP, POP, IMAP, FTP)]
    rpc = stack.enter_context(SimpleXMLRPCServer(ADDRESS, logRequests=False, allow_none=True))
    rpc.register_function(lambda *items: list(reversed(items)), 'echo')
    web = stack.enter_context(make_server(*ADDRESS, application, handler_class=QuietRequest))
    peers.extend((rpc, web))
    print(*(p.server_address[1] for p in peers), flush=True)
    for peer in peers:
        peer.timeout = 12
        peer.handle_request()
