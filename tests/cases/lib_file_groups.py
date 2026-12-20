import fileinput, filecmp
from pathlib import Path
from tempfile import TemporaryDirectory
with TemporaryDirectory() as base:
    root = Path(base)
    a = root / 'in'
    b = root / 'out'
    a.mkdir()
    b.mkdir()
    names = ['a.txt', 'b.txt']
    for name, data in zip(names, ['α\nb\n', '雪\n']):
        (a / name).write_text(data, encoding='utf-8')
        (b / name).write_text(data, encoding='utf-8')
    with fileinput.input([str(a / name) for name in names], encoding='utf-8') as stream:
        for line in stream:
            print(stream.lineno(), stream.filelineno(), stream.isfirstline(), line.strip())
    (b / 'b.txt').write_text('changed', encoding='utf-8')
    left, right = str(a), str(b)
    print(filecmp.cmpfiles(left, right, names, shallow=False))
    group = filecmp.dircmp(left, right, shallow=False)
    print(group.same_files, group.diff_files, group.common_files)

