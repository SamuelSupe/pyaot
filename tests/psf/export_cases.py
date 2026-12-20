"""Refresh time only. Export literal upstream snippets for native compilation."""
import ast
import doctest
import importlib
import inspect
import json
from pathlib import Path
import sys
import textwrap
import unittest
from test import support
from test import test_type_params, test_type_aliases, test_patma, test_pep646_syntax

root = Path(sys.argv[1]).resolve()
package = root / 'test' / '_linked_cases'
package.mkdir(exist_ok=True, parents=True)
negative = root / 'syntax'
negative.mkdir(exist_ok=True)
valid = {}
invalid = []
active = None


def record_bad(origin, source):
    try:
        compile(source, '<fixture>', 'exec')
    except SyntaxError as error:
        row = dict(method=origin, path=f's{len(invalid):04}.py',
                   line=error.lineno, column=error.offset, reason=error.msg)
        (negative / row['path']).write_text(source)
        invalid.append(row)
    else:
        raise AssertionError(origin)


def observe_run_code(source, extra_names=None):
    assert not extra_names
    code = textwrap.dedent(source)
    name = valid.setdefault(code, dict(module=f'm{len(valid):04}', methods=[]))
    name['methods'].append(active.id())
    return support.run_code(source)


def observe_bad(case, statement, *args, **kwargs):
    record_bad(case.id(), statement)
    return support.check_syntax_error(case, statement, *args, **kwargs)


for module in (test_type_params, test_type_aliases):
    module.run_code = observe_run_code
    module.check_syntax_error = observe_bad
    for group in unittest.defaultTestLoader.loadTestsFromModule(module):
        for active in group:
            if not isinstance(active, unittest.TestCase):
                continue
            method = getattr(active, active._testMethodName)
            if not {'run_code', 'check_syntax_error'}.intersection(method.__code__.co_names):
                continue
            result = active.run()
            if not result.wasSuccessful():
                raise AssertionError((active, result.failures, result.errors))

def syntax_pattern(case, code):
    record_bad(case.id(), inspect.cleandoc(code))

test_patma.TestSyntaxErrors.assert_syntax_error = syntax_pattern
for active in unittest.defaultTestLoader.loadTestsFromTestCase(test_patma.TestSyntaxErrors):
    result = active.run()
    assert result.wasSuccessful(), (active, result.failures, result.errors)

# Splitting the interactive examples preserves shared state but removes the
# need for an interactive interpreter or an executable doctest framework.
out = ['"""Generated from the PSF PEP 646 syntax doctest."""']
examples = doctest.DocTestParser().get_examples(test_pep646_syntax.doctests)
checks = 0
for i, sample in enumerate(examples):
    if sample.exc_msg:
        record_bad(f'test.test_pep646_syntax.doctests.{i}', sample.source)
        continue
    if not sample.want:
        out.append(sample.source)
        continue
    tree = ast.parse(sample.source)
    expr = tree.body[-1]
    assert isinstance(expr, ast.Expr)
    out += [ast.get_source_segment(sample.source, stmt) for stmt in tree.body[:-1]]
    out.append(f'assert repr({ast.get_source_segment(sample.source, expr.value)}) == {sample.want.rstrip()!r}, "example {i}"')
    checks += 1
out.append(f'print("PEP 646: {checks} outputs verified")')
(root / 'pep646_cases.py').write_text('\n'.join(out)+'\n')

dispatch = [
    '"""Each key names one complete, precompiled upstream source file."""',
    'from textwrap import dedent', '', '',
    'def run_code(code, extra_names=None):',
    '    if extra_names:',
    '        raise ValueError("unregistered namespace")',
    '    source = dedent(code)',
]
for source, row in valid.items():
    name = row['module']
    (package / (name + '.py')).write_text(source)
    dispatch += [f'    if source == {source!r}:', f'        from . import {name}', f'        return vars({name})']
dispatch.append('    raise ValueError("source was not registered at compile time")')
(package / '__init__.py').write_text('\n'.join(dispatch)+'\n')
# Keep all test_syntax inputs that are invalid as stand-alone files.
# A few interactive or expression-only diagnostics do not apply in exec mode.
from test import test_fstring, test_syntax, test_tstring
import warnings


def negative_file(origin, source):
    if not isinstance(source, str):
        return
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        try:
            compile(source, "<fixture>", "exec")
        except SyntaxError:
            record_bad(origin, source)


def capture_fstrings(case, exc, regex, strings):
    if exc is SyntaxError:
        for source in strings:
            negative_file(case.id(), source)


def capture_syntax(case, code, *args, **kwargs):
    negative_file(case.id(), code)


for number, sample in enumerate(doctest.DocTestParser().get_examples(test_syntax.__doc__)):
    if sample.exc_msg:
        negative_file(f"test.test_syntax.doctests.{number}", sample.source)
for cls, helper, observer in (
    (test_fstring.TestCase, 'assertAllRaise', capture_fstrings),
    (test_syntax.SyntaxErrorTestCase, '_check_error', capture_syntax),
    (test_syntax.LazyImportRestrictionTestCase, '_check_error', capture_syntax),
):
    old = getattr(cls, helper)
    setattr(cls, helper, observer)
    try:
        for case in unittest.defaultTestLoader.loadTestsFromTestCase(cls):
            method = getattr(case, case._testMethodName)
            if case._testMethodName in vars(cls) and helper in method.__code__.co_names:
                result = case.run()
                assert result.wasSuccessful(), (case, result.failures, result.errors)
    finally:
        setattr(cls, helper, old)


# These template-string assertions use eval only for syntax diagnostics.
# Compile the same literal inputs in the oracle and register the files.
def template_input(source):
    negative_file(case.id(), source)
    compile(source, "<template>", "eval")
    raise AssertionError("expected a syntax error")


test_tstring.eval = template_input
try:
    for name in ("test_conversions", "test_syntax_errors", "test_literal_concatenation"):
        case = test_tstring.TestTString(name)
        result = case.run()
        assert result.wasSuccessful(), (case, result.failures, result.errors)
finally:
    del test_tstring.eval

for path, data in [(negative / 'manifest.json', invalid), (package / 'origins.json', list(valid.values()))]:
    path.write_text(json.dumps(data, indent=2, ensure_ascii=False)+'\n')
print(len(valid), 'valid modules,', len(invalid), 'syntax errors,', len(examples), 'interactive examples,', checks, 'repr comparisons')

# The interactive suite shares the same namespace across examples. Keep the
# original statements and exception messages inside one compiled test method.
from test import test_unpack
parts = []
for i, sample in enumerate(doctest.DocTestParser().get_examples(test_unpack.doctests)):
    if sample.exc_msg:
        exc, _, message = sample.exc_msg.strip().partition(': ')
        exc = exc.split('.')[-1]
        parts += [f'with self.assertRaises({exc}) as error:',
                  textwrap.indent(sample.source.rstrip(), '    '),
                  f'self.assertEqual(str(error.exception), {message!r})']
    elif sample.want:
        parts.append(f'self.assertEqual(repr({sample.source.strip()}), {sample.want.rstrip()!r}, "example {i}")')
    else:
        parts.append(sample.source.strip())

# Extract the 400-target source through the fixture's own builder. This
# callback runs only when exporting fixtures using the CPython reference.
cases = []
def record_extended(code, ns):
    cases.append(code)
    exec(code, ns)
test_unpack.exec = record_extended
test_unpack.TestCornerCases('test_extended_oparg_not_ignored').test_extended_oparg_not_ignored()
assert len(cases) == 1
static = (
    '"""Static projections of Lib/test/test_unpack.py, generated by export_cases.py."""\n'
    'import unittest\n\n\n' + cases[0] + '\n\n'
    'class StaticUnpacking(unittest.TestCase):\n'
    '    def test_extended_assignment(self):\n'
    '        for _ in range(30):\n'
    '            self.assertEqual(unpack_400(range(400)), 399)\n\n'
    '    def test_interactive_examples(self):\n'
    + textwrap.indent('\n'.join(parts), '        ') + '\n'
)
(root / 'test' / 'static_unpack.py').write_text(static)

