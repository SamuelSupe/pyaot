alias = eval
try:
    alias('1')
except* BaseException as e:
    print("caught")
finally:
    print("released")
