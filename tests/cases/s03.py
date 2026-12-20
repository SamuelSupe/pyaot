def echo(x):
    print('eval', x)
    return x

print(echo(3) < echo(2) < echo(100))
print(echo(3) < echo(4) < echo(5))
print((0 and echo('no')) or echo('yes'))
