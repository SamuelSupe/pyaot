import csv, io
for options in [dict(delimiter='||'),dict(escapechar='"'),dict(delimiter='\n'),dict(quotechar=None,quoting=1),dict(quoting=123)]:
    try: csv.reader([],**options)
    except Exception as e: print(type(e).__name__)
print(csv.reader([],quotechar=None).dialect.quoting)
for rows in [['"unfinished'], ['"a"x,item'], ['two\nlines'],[b'bytes']]:
    try: print(list(csv.reader(rows,strict=True)))
    except csv.Error as e: print(type(e).__name__)
old=csv.field_size_limit(3)
try: print(list(csv.reader(['a,abcd,3'])))
except csv.Error as e: print(str(e))
print(csv.field_size_limit(old), old)
for sample in ['name,age,city\nJane,26,Pune\nBob,30,Rome\n', 'name|"text"\nabc|"it, was, quoted"\n']:
    d = csv.Sniffer().sniff(sample)
    print(d.delimiter,d.quotechar,d.skipinitialspace,list(csv.reader(io.StringIO(sample), d)))
print(csv.Sniffer().has_header('name,age\nalice,12\nbob,31\n'))
