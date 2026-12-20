import sys, syslog
events = []
def audit(event, args):
    if event.startswith("syslog."):
        events.append((event, args))
sys.addaudithook(audit)
sys.argv[0] = "/path/to/log-check"
syslog.openlog(logoption=syslog.LOG_PID, facility=syslog.LOG_LOCAL2)
syslog.openlog("new ident")
syslog.closelog()
old = syslog.setlogmask(syslog.LOG_UPTO(syslog.LOG_ERR))
events.clear()
syslog.syslog("filtered %s")
syslog.syslog(syslog.LOG_DEBUG, "debug")
syslog.closelog()
syslog.closelog()
print(events)
print(syslog.setlogmask(old))
for name in ["LOG_INFO", "LOG_FTP", "LOG_LOCAL7", "LOG_WARNING", "LOG_ERR"]:
    print(name, getattr(syslog, name))
for fn, args in [(syslog.openlog, (None,)), (syslog.openlog, ("\ud800",)),
                 (syslog.syslog, ("a\0b",)), (syslog.syslog, (b"msg",))]:
    try:
        fn(*args)
    except Exception as exc:
        print(type(exc).__name__)
