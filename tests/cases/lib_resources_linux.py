import resource as r
print(r.getpagesize()>0,r.RLIMIT_NOFILE==r.RLIMIT_OFILE,r.RLIM_INFINITY>0)
soft,hard=r.getrlimit(r.RLIMIT_NOFILE)
print(0<=soft<=hard)
r.setrlimit(r.RLIMIT_NOFILE,(soft,hard))
print(r.getrlimit(r.RLIMIT_NOFILE)==(soft,hard))
for who in [r.RUSAGE_SELF,r.RUSAGE_CHILDREN,r.RUSAGE_THREAD]:
    usage=r.getrusage(who)
    print(len(usage),usage.ru_utime>=0,usage.ru_stime>=0,usage.ru_nivcsw>=0)
try:r.getrlimit(999)
except ValueError as e: print(type(e).__name__)

