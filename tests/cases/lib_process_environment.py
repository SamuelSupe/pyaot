from subprocess import Popen, PIPE
for env in ({"fruit\0vegetable": "cabbage"}, {"fruit": "orange\0vegetable"},
            {"fruit=orange": "lemon"}, {"fruit": "orange=lemon"}):
    try:
        with Popen(["/bin/sh", "-c", 'printf %s "$fruit"'], stdout=PIPE, env=env) as child:
            print(child.communicate(), child.returncode)
    except ValueError as e:
        print(type(e).__name__)
