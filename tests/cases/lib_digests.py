import hashlib as h, hmac
from io import BytesIO
for name in ("md5", "sha1", "sha224", "sha256", "sha384", "sha512", "sha3_224", "sha3_256", "sha3_384", "sha3_512", "blake2b", "blake2s", "shake_128", "shake_256"):
    a = h.new(name, b"abc")
    b = a.copy()
    a.update(b"d")
    print(a.name, a.block_size, a.digest_size, a.hexdigest()[:25] if a.digest_size else a.hexdigest(16))
    if b.digest_size:
        print(b.digest()[:8].hex())
print(h.blake2s(b"hello", digest_size=9).hexdigest())
print(h.file_digest(BytesIO(b"abc"), "sha256").hexdigest())
with open("data.txt", "wb") as file: file.write(b"data" * 13)
with open("data.txt", "rb") as file:
    print(h.file_digest(file, h.md5, _bufsize=7).hexdigest())
mac = hmac.new(b"k", b"abc", h.sha256)
print(mac.name, mac.hexdigest(), hmac.compare_digest(mac.digest(), hmac.digest(b"k", b"abc", "sha256")))
print(hmac.compare_digest("a", "b"))
