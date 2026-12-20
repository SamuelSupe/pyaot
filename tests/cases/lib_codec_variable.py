import os
for encoding, payload in [('unicode-escape',b'x\\101\\N{EURO SIGN}\\U0001f600\\r\\n\\tEND'),
                          ('raw-unicode-escape',b'a\\u6211\\u000d\nZ\\U0001f354')]:
    with open('variable-stream.dat','wb') as file: file.write(payload)
    with open('variable-stream.dat',encoding=encoding) as file:
        print(repr(file.read(2)),repr(file.readline()),repr(file.read(1)),repr(file.read()),repr(file.newlines))
    os.remove('variable-stream.dat')
