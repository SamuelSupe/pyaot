import dis
def classify(v):
    if v < 0:
        return 'below'
    return 'ok'
instructions=list(dis.get_instructions(classify))
branches=[i for i in instructions if i.opcode in dis.hasjump]
print(bool(instructions),bool(branches),all(i.positions.lineno for i in branches))
print(dis.Bytecode(classify).codeobj is classify.__code__, 'classify' in dis.code_info(classify))
print(all(i.jump_target is not None for i in branches))

