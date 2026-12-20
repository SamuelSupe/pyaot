import glob, shutil, os, fnmatch
from pathlib import Path
os.makedirs('src/sub')
try:
    for name in ('a.py','b.txt','sub/c.py','.hidden.py','sub/.child','[q].txt'):
        (Path('src')/name).touch()
    print(sorted(glob.glob('src/**/*.py',recursive=True)))
    print(sorted(glob.iglob('**/*.py',root_dir='src',recursive=True,include_hidden=True)))
    print(sorted(glob.glob(b'src/*.txt')))
    print(glob.glob(glob.escape('src/[q].txt')))
    print(glob.escape(b'a?*.py'),fnmatch.fnmatch(b'abc.txt',b'[ab]*.txt'))
    fd=os.open('src',os.O_RDONLY)
    try: print(sorted(glob.glob('*.py',dir_fd=fd)))
    finally: os.close(fd)
finally:
    shutil.rmtree('src')
