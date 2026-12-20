"""Measure precompiled callables with Timer, timeit or repeat.

Nontrivial source strings cannot be compiled at run time.
"""

import gc
import itertools
import sys
import time

__all__ = ["Timer", "timeit", "repeat", "default_timer"]

dummy_src_name = "<timeit-src>"
default_number = 1000000
default_repeat = 5
default_timer = time.perf_counter
default_target_time = 0.2

def reindent(src, indent):
    """Helper to reindent a multi-line statement."""
    return src.replace("\n", "\n" + " " * indent)


class Timer:
    """Measure a callable using a separate optional setup action and clock.

    Use timeit() for one batch and repeat() for several batches. Empty
    statements and the default 'pass' need no call at all.
    """

    def __init__(self, stmt="pass", setup="pass", timer=default_timer,
                 globals=None):
        """Constructor.  See class doc string."""
        self.timer = timer
        self.src = None

        def action(item, name):
            if callable(item):
                return item
            if not isinstance(item, str):
                raise ValueError(f"{name} is neither a string nor callable")
            if all(line.partition('#')[0].strip() in ('', 'pass')
                   for line in item.splitlines()):
                return None
            raise NotImplementedError(f"native timeit requires a callable for {name}")

        before = action(setup, 'setup')
        measure = action(stmt, 'stmt')

        def inner(iterator, timer):
            if before is not None:
                before()
            start = timer()
            if measure is not None:
                for _ in iterator:
                    measure()
            else:
                for _ in iterator:
                    pass
            return timer() - start

        self.inner = inner

    def print_exc(self, file=None, **kwargs):
        """Helper to print a traceback from the timed code.

        Typical use:

            t = Timer(...)       # outside the try/except
            try:
                t.timeit(...)    # or t.repeat(...)
            except:
                t.print_exc()

        The advantage over the standard traceback is that source lines
        in the compiled template will be displayed.

        The optional file argument directs where the traceback is
        sent; it defaults to sys.stderr.

        The optional colorize keyword argument controls whether the
        traceback is colorized; it defaults to False for programmatic
        usage. When used from the command line, this is automatically
        set based on terminal capabilities.
        """
        import linecache, traceback
        if self.src is not None:
            linecache.cache[dummy_src_name] = (len(self.src),
                                               None,
                                               self.src.split("\n"),
                                               dummy_src_name)
        # else the source is already stored somewhere else

        kwargs['colorize'] = kwargs.get('colorize', False)
        traceback.print_exc(file=file, **kwargs)

    def timeit(self, number=default_number):
        """Time 'number' executions of the main statement.

        To be precise, this executes the setup statement once, and
        then returns the time it takes to execute the main statement
        a number of times, as float seconds if using the default timer.   The
        argument is the number of times through the loop, defaulting
        to one million.  The main statement, the setup statement and
        the timer function to be used are passed to the constructor.
        """
        it = itertools.repeat(None, number)
        gcold = gc.isenabled()
        gc.disable()
        try:
            timing = self.inner(it, self.timer)
        finally:
            if gcold:
                gc.enable()
        return timing

    def repeat(self, repeat=default_repeat, number=default_number):
        """Call timeit() a few times.

        This is a convenience function that calls the timeit()
        repeatedly, returning a list of results.  The first argument
        specifies how many times to call timeit(), defaulting to 5;
        the second argument specifies the timer argument, defaulting
        to one million.

        Note: it's tempting to calculate mean and standard deviation
        from the result vector and report these.  However, this is not
        very useful.  In a typical case, the lowest value gives a
        lower bound for how fast your machine can run the given code
        snippet; higher values in the result vector are typically not
        caused by variability in Python's speed, but by other
        processes interfering with your timing accuracy.  So the min()
        of the result is probably the only number you should be
        interested in.  After that, you should look at the entire
        vector and apply common sense rather than statistics.
        """
        r = []
        for i in range(repeat):
            t = self.timeit(number)
            r.append(t)
        return r

    def autorange(self, callback=None, target_time=default_target_time):
        """Return the number of loops and time taken so that
        total time >= target_time (default is 0.2 seconds).

        Calls the timeit method with increasing numbers from the sequence
        1, 2, 5, 10, 20, 50, ... until the target time is reached.
        Returns (number, time_taken).

        If *callback* is given and is not None, it will be called after
        each trial with two arguments: ``callback(number, time_taken)``.
        """
        i = 1
        while True:
            for j in 1, 2, 5:
                number = i * j
                time_taken = self.timeit(number)
                if callback:
                    callback(number, time_taken)
                if time_taken >= target_time:
                    return (number, time_taken)
            i *= 10


def timeit(stmt="pass", setup="pass", timer=default_timer,
           number=default_number, globals=None):
    """Convenience function to create Timer object and call timeit method."""
    return Timer(stmt, setup, timer, globals).timeit(number)


def repeat(stmt="pass", setup="pass", timer=default_timer,
           repeat=default_repeat, number=default_number, globals=None):
    """Convenience function to create Timer object and call repeat method."""
    return Timer(stmt, setup, timer, globals).repeat(repeat, number)


def main(args=None, *, _wrap_timer=None):
    """Main program, used when run as a script.

    The optional 'args' argument specifies the command line to be parsed,
    defaulting to sys.argv[1:].

    The return value is an exit code to be passed to sys.exit(); it
    may be None to indicate success.

    When an exception happens during timing, a traceback is printed to
    stderr and the return value is 1.  Exceptions at other times
    (including the template compilation) are not caught.

    '_wrap_timer' is an internal interface used for unit testing.  If it
    is not None, it must be a callable that accepts a timer function
    and returns another timer function (used for unit testing).
    """
    import argparse
    if args is None:
        args = sys.argv[1:]
    import _colorize
    colorize = _colorize.can_colorize()
    theme = _colorize.get_theme(force_color=colorize).timeit
    reset = theme.reset

    epilog = """\
A multi-line statement may be given by specifying each line as a
separate argument; indented lines are possible by enclosing an
argument in quotes and using leading spaces. Multiple `-s` options are
treated similarly.

If `-n` is not given, a suitable number of loops is calculated by trying
increasing numbers from the sequence 1, 2, 5, 10, 20, 50, ... until the
total time is at least `--target-time` seconds.

Note: there is a certain baseline overhead associated with executing a
pass statement. It differs between versions. The code here doesn't try
to hide it, but you should be aware of it. The baseline overhead can be
measured by invoking the program without arguments."""

    parser = argparse.ArgumentParser(
        prog="python -m timeit",
        description="""\
Tool for measuring execution time of small code snippets.

This module avoids a number of common traps for measuring execution
times. See also Tim Peters' introduction to the Algorithms chapter in
the Python Cookbook, published by O'Reilly.

Library usage: see the `Timer` class.""",
        epilog=epilog,
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    parser.add_argument(
        "-n",
        "--number",
        type=int,
        default=0,
        help="how many times to execute 'statement' (default: see below)",
    )
    parser.add_argument(
        "-r",
        "--repeat",
        type=int,
        default=default_repeat,
        help="how many times to repeat the timer (default %(default)s)",
    )
    parser.add_argument(
        "-s",
        "--setup",
        action="append",
        default=[],
        help="statement to be executed once initially. "
        "Execution time of this setup statement is NOT timed. "
        "(default 'pass')",
    )
    parser.add_argument(
        "-p",
        "--process",
        action="store_true",
        help="use `time.process_time()` (default is `time.perf_counter()`)",
    )
    parser.add_argument(
        "-t",
        "--target-time",
        type=float,
        default=default_target_time,
        help="if `--number` is 0 the code will run until it takes "
        "at least this many seconds (default %(default)s)",
    )
    parser.add_argument(
        "-v",
        "--verbose",
        action="count",
        default=0,
        help="print raw timing results; repeat for more digits precision",
    )
    parser.add_argument(
        "-u",
        "--unit",
        default=None,
        choices=["nsec", "usec", "msec", "sec"],
        help="set the output time unit",
    )
    parser.add_argument(
        "statement",
        nargs="*",
        default=["pass"],
        help="statement to be timed (default 'pass')",
    )
    try:
        ns = parser.parse_args(args)
    except SystemExit as e:
        return e.code

    timer = time.process_time if ns.process else default_timer
    stmt = "\n".join(ns.statement) or "pass"
    number = ns.number
    target_time = ns.target_time
    setup = "\n".join(ns.setup) or "pass"
    repeat = max(ns.repeat, 1)
    verbose = ns.verbose
    time_unit = ns.unit
    units = {"nsec": 1e-9, "usec": 1e-6, "msec": 1e-3, "sec": 1.0}
    precision = 3 + max(verbose - 1, 0)

    # Include the current directory, so that local imports work (sys.path
    # contains the directory of this script, rather than the current
    # directory)
    import os
    sys.path.insert(0, os.curdir)
    if _wrap_timer is not None:
        timer = _wrap_timer(timer)

    t = Timer(stmt, setup, timer)
    if number == 0:
        # determine number so that total time >= target_time
        callback = None
        if verbose:
            def callback(number, time_taken):
                s = "" if number == 1 else "s"
                print(
                    f"{number} loop{s} "
                    f"{theme.punctuation}-> "
                    f"{theme.timing}{time_taken:.{precision}g} sec{reset}"
                )

        try:
            number, _ = t.autorange(callback, target_time)
        except:
            t.print_exc(colorize=colorize)
            return 1

        if verbose:
            print()

    try:
        raw_timings = t.repeat(repeat, number)
    except:
        t.print_exc(colorize=colorize)
        return 1

    def format_time(dt):
        unit = time_unit

        if unit is not None:
            scale = units[unit]
        else:
            scales = [(scale, unit) for unit, scale in units.items()]
            scales.sort(reverse=True)
            for scale, unit in scales:
                if dt >= scale:
                    break

        return "%.*g %s" % (precision, dt / scale, unit)

    if verbose:
        raw = f"{theme.punctuation}, ".join(
            f"{theme.timing}{t}" for t in map(format_time, raw_timings)
        )
        print(f"raw times: {raw}{reset}")
        print()
    timings = [dt / number for dt in raw_timings]

    best = min(timings)
    worst = max(timings)
    s = "" if number == 1 else "s"
    print(
        f"{number} loop{s}, best of {repeat}: "
        f"{theme.best}{format_time(best)}{reset} "
        f"{theme.per_loop}per loop{reset}"
    )

    if worst >= best * 4:
        import warnings

        print(file=sys.stderr)
        warnings.warn_explicit(
            f"{theme.warning}The test results are likely unreliable. "
            f"The {theme.warning_worst}worst time ({format_time(worst)})"
            f"{theme.warning} was more than four times slower than the "
            f"{theme.warning_best}best time ({format_time(best)})"
            f"{theme.warning}.{reset}",
            UserWarning, "", 0,
        )
    return None


if __name__ == "__main__":
    sys.exit(main())
