from wsproto import WSConnection, ConnectionType
from wsproto.events import Request, AcceptConnection, TextMessage, Ping, CloseConnection
a, b = WSConnection(ConnectionType.CLIENT), WSConnection(ConnectionType.SERVER)
def send(sender, receiver, event):
    packet=sender.send(event)
    receiver.receive_data(packet)
    return list(receiver.events())[0]
req=send(a,b,Request(host="localhost",target="/stream",subprotocols=["demo"]))
print(req.target, req.subprotocols)
print(send(b,a,AcceptConnection(subprotocol="demo")).subprotocol)
print(send(a,b,TextMessage(data="数据")).data)
ping = send(b,a,Ping(payload=b"keep"))
print(send(a,b,ping.response()).payload)
closing = send(a,b,CloseConnection(code=1000,reason="done"))
print(send(b,a,closing.response()).reason, a.state.name, b.state.name)

