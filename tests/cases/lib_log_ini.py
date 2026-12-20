import io, logging, logging.config
config = """
[loggers]
keys=root
[handlers]
keys=h
[formatters]
keys=brief
[logger_root]
level=INFO
handlers=h
[handler_h]
class=StreamHandler
level=WARNING
formatter=brief
args=(sys.stdout,)
[formatter_brief]
format=%(levelname)s@%(name)s %(message)s
"""
logging.config.fileConfig(io.StringIO(config))
logger=logging.getLogger('test')
logger.info('skip')
logger.error('test %s',42)

