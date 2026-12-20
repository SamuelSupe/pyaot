import hashlib
import hmac
import io
import warnings

for start in (0, 3, 6, 19):
    stream = io.BytesIO(b'abcdef')
    stream.seek(start)
    result = hashlib.file_digest(stream, 'sha256')
    print(start, result.digest() == hashlib.sha256(b'abcdef'[start:]).digest(), stream.tell())
    stream.close()


class Stream:
    def __init__(self, content):
        self.file = io.BytesIO(content)
    def getbuffer(self):
        raise AssertionError('only BytesIO can use the direct buffer path')
    def readinto(self, buf):
        return self.file.readinto(buf)
    def readable(self):
        return True


stream = Stream(b'one:two:three')
stream.file.seek(4)
mac = hmac.new(b'fixture', digestmod='sha256')
print(hashlib.file_digest(stream, lambda: mac, _bufsize=3) is mac)
print(mac.hexdigest(), stream.file.tell())
with warnings.catch_warnings(record=True) as seen:
    warnings.simplefilter('always')
    print(hashlib.new('SHA256', string=b'test').digest() == hashlib.sha256(data=b'test').digest())
    print([w.category.__name__ for w in seen])

for algo in ['sha256', 'sha512', 'sha3_256']:
    for length in (None, 12):
        print(algo, hashlib.pbkdf2_hmac(algo, memoryview(b'example'), bytearray(b'salt'), 16, length).hex())
print(hashlib.scrypt(b'example', salt=b'input', n=32, r=2, p=1, dklen=20).hex())
for run in [
        lambda: hashlib.pbkdf2_hmac('not-a-hash', b'a', b'b', 1),
        lambda: hashlib.pbkdf2_hmac('sha256', 'a', b'b', 1),
        lambda: hashlib.pbkdf2_hmac('sha256', b'a', b'b', 0),
        lambda: hashlib.pbkdf2_hmac('sha256', b'a', b'b', 1, -1),
        lambda: hashlib.scrypt(b'a', salt=b'b', n=3, r=1, p=1),
        lambda: hashlib.scrypt(b'a', salt=b'b', n=32, r=1, p=1, maxmem=4)]:
    try:
        run()
    except Exception as exc:
        print(type(exc).__name__)
