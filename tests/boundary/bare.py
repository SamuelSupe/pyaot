alias = eval
try:
    alias('1')
except:
    print("caught")
finally:
    print("released")
