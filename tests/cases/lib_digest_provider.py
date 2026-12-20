import hashlib, hmac
from _hashlib import hmac_new, openssl_sha256
for name in ("sha512_224", "sha512_256", "ripemd160", "sm3", "md5-sha1"):
    print(name in hashlib.algorithms_available)
    h = hashlib.new(name, b"message")
    c = h.copy()
    h.update(memoryview(b" suffix"))
    print(h.name, h.digest_size, h.block_size, c.hexdigest(), h.hexdigest())
for key in (b"", b"sample", bytearray(b"large" * 50)):
    for alg in ("sha256", "sha3_512", "sha512_256"):
        value = hmac.new(key, b"sample", alg)
        changed = value.copy()
        changed.update(memoryview(b"-more"))
        print(value.name, value.digest_size, value.block_size,
              value.hexdigest(), hmac.compare_digest(
                  changed.digest(), hmac.digest(key, b"sample-more", alg)))
print(hmac_new(b"sample", b"message", openssl_sha256).hexdigest())
try:
    hmac_new(b"sample", digestmod="shake_256")
except ValueError as e:
    print(type(e).__name__)
