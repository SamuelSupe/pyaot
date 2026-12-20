import io, logging, logging.config, sys
stream=io.StringIO()
config={
 'version':1,'disable_existing_loggers':False,
 'formatters':{'f':{'format':'{name}|{levelname}|{message}', 'style':'{'}},
 'handlers': {'stream':{'class':'logging.StreamHandler','formatter':'f','stream':stream}},
 'loggers':{'demo': {'handlers':['stream'],'level':'INFO','propagate':False}}}
logging.config.dictConfig(config)
logger=logging.getLogger('demo.part')
logger.info('你好 %s','user')
logger.debug('skipped')
logging.config.dictConfig({'version':1,'incremental':True,'loggers':{'demo':{'level':'DEBUG'}}})
logger.debug('ok')
print(stream.getvalue())
logging.config.dictConfig({'version':1,'handlers':{'stdout':{'class':'logging.StreamHandler','stream':'ext://sys.stdout'}},'root':{'handlers':['stdout'],'level':'INFO'}})
logging.warning('console')

