import argparse
p = argparse.ArgumentParser(prog="reports", description="collect reports", color=False, exit_on_error=False)
p.add_argument("inputs", nargs="+")
p.add_argument("-v", "--verbose", action="count", default=0)
p.add_argument("--size", type=int, choices=range(1, 5), default=3, help="size %(default)s")
p.add_argument("--cache", action=argparse.BooleanOptionalAction)
args, rest = p.parse_known_args(["--size=4", "-vv", "a", "b", "--no-cache", "--other"])
print(vars(args), rest)
print(p.format_usage(), end="")
print(p.format_help(), end="")
try:
    p.parse_args(["a", "--size", "7"])
except argparse.ArgumentError as e:
    print(e.argument_name, "invalid choice" in str(e))
