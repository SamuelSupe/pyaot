try:
    raise ExceptionGroup('many', [ValueError('a'), TypeError('b'), ExceptionGroup('nested', [TypeError('c')])])
except* ValueError as group:
    print(group.message, [str(e) for e in group.exceptions])
except* TypeError as group:
    print(type(group).__name__, len(group.exceptions), group.exceptions[1].message)

try:
    try:
        raise ExceptionGroup('both', [ValueError('v'), KeyError('k')])
    except* ValueError:
        raise LookupError('new')
except BaseExceptionGroup as group:
    print([type(e).__name__ for e in group.exceptions])
