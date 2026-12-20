import io
from rich.console import Console
from rich.table import Table
from rich.panel import Panel
from rich.text import Text
from rich.pretty import pretty_repr
from colorama import Fore, Style
out=io.StringIO()
console= Console(file=out, width=48, force_terminal=False, color_system=None, record=True)
table=Table(title="Build")
table.add_column("Target", style="cyan")
table.add_column("Count", justify="right")
table.add_row("测试", "5")
table.add_row("linux", "7")
console.print(table)
console.print(Panel.fit(Text.from_markup("[bold]Hello[/] 🌿"), title="Done"))
print(console.export_text() == out.getvalue())
print(out.getvalue(), end='')
print(pretty_repr({"a":1, "b":[1,2,3]}, max_width=10))
print(repr(Fore.GREEN + 'PASS' + Style.RESET_ALL))
