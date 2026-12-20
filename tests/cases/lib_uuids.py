import uuid
origin = uuid.UUID("12345678-1234-5678-9abc-0123456789ab")
print(origin.hex, origin.fields, origin.version, origin.variant, origin.urn)
print(uuid.UUID(bytes_le=origin.bytes_le) == origin)
print(uuid.uuid3(uuid.NAMESPACE_DNS, "example.com"), uuid.uuid5(uuid.NAMESPACE_URL, "https://example.org"))
for f in (uuid.uuid4, uuid.uuid7, uuid.uuid8):
    a = f()
    print(len(a.bytes), a.version, a.variant == uuid.RFC_4122, a != f())
print(uuid.NIL.int, uuid.MAX.int == 2**128 - 1)
