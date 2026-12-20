import h11
client, server = h11.Connection(h11.CLIENT), h11.Connection(h11.SERVER)
req = h11.Request(method="POST", target="/events", headers=[("host","localhost"),("Content-Length","3")])
wire = client.send(req) + client.send(h11.Data(data=b'xyz')) + client.send(h11.EndOfMessage())
server.receive_data(wire[:11])
print(server.next_event() is h11.NEED_DATA, type(h11.DONE) is h11.DONE)
server.receive_data(wire[11:])
for i in range(3):
    event = server.next_event()
    print(type(event).__name__, getattr(event,"target",None), getattr(event,"data",None))
print(client.our_state, server.their_state)
reply = server.send(h11.Response(status_code=200,headers=[]))
reply += server.send(h11.Data(data=b'pong')) + server.send(h11.EndOfMessage())
client.receive_data(reply)
for i in range(3):
    event = client.next_event()
    print(type(event).__name__, getattr(event,"status_code",None), getattr(event,"data",None))
client.start_next_cycle()
print(client.our_state, client.their_state)
try:
    h11.Request(method='GET',target='/',headers=[])
except h11.LocalProtocolError as e:
    print(e.error_status_hint)

