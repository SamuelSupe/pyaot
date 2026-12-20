import logging, os
log=logging.getLogger('file')
log.setLevel('INFO')
log.propagate=False
h=logging.FileHandler('events.log',encoding='utf-8',delay=True)
h.setFormatter(logging.Formatter('$name $levelname $message',style='$'))
class Allow(logging.Filter):
    def filter(self,record): return record.msg!='drop'
h.addFilter(Allow())
log.addHandler(h)
print(os.path.exists('events.log'))
log.info('drop')
print(os.path.exists('events.log'))
log.critical('异常 %d',2)
log.info('ok')
h.flush()
h.close()
print(open('events.log',encoding='utf-8').read().splitlines())
log.removeHandler(h)
print(log.hasHandlers(),logging.getLevelName(50))
