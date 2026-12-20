for factory in (map, zip):
    for sizes in [(0, 0), (1, 2), (2, 1), (2, 2, 1), (1, 1, 2), (2, 2, 2)]:
        args = [range(s) for s in sizes]
        if factory is map:
            args.insert(0, max)
        try:
            print(list(factory(*args, strict=True)))
        except ValueError as exc:
            print(exc)
