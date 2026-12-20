import click
@click.command()
@click.argument('name')
@click.option('--count','-c',type=click.IntRange(1,5),default=1)
@click.option('--loud',is_flag=True)
def hello(name,count,loud):
    for i in range(count):
        msg=f'{i+1} hello {name}'
        click.echo(msg.upper() if loud else msg)
hello(prog_name='demo')
