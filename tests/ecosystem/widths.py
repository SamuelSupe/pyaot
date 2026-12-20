from wcwidth import wcwidth,wcswidth
for s in ['abc','观测云','A\u0301','🙂','🐈\u200d⬛','\r','\0','⏰']:
    print([wcwidth(c) for c in s],wcswidth(s))
