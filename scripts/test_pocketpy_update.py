"""Run the weekly PocketPy update check with fake curl and gh, without network."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
WORKFLOW = ROOT / '.github/workflows/pocketpy-update.yml'
TOKEN = 'secret-test-token'

CURL = r'''
import json, os
from pathlib import Path
import sys
arguments = sys.argv[1:]
url = arguments[-1]
header = sys.stdin.read() if '@-' in arguments else ''
with open(os.environ['CURL_CALLS'], 'a') as log:
    log.write(json.dumps([arguments, header]) + '\n')
answers = Path(os.environ['ANSWERS'])
if url == 'https://api.github.com/repos/pocketpy/pocketpy/releases/latest':
    answer = answers / 'release.json'
    if not answer.exists():
        print('curl: (22) The requested URL returned error: 403', file=sys.stderr)
        raise SystemExit(22)
    sys.stdout.write(answer.read_text())
else:
    prefix = 'https://github.com/pocketpy/pocketpy/releases/download/'
    assert url.startswith(prefix), url
    answer = answers / url.removeprefix(prefix)
    output = Path(arguments[arguments.index('--output') + 1])
    if not answer.exists():
        output.write_text('partial answer')
        raise SystemExit(22)
    output.write_bytes(answer.read_bytes())
'''

GH = r'''
import json, os
from pathlib import Path
import sys
arguments = sys.argv[1:]
def option(name):
    return arguments[arguments.index(name) + 1]
assert os.environ['GH_TOKEN'] and option('--repo') == 'owner/project'
store = Path(os.environ['ISSUES'])
issues = json.loads(store.read_text())
if arguments[:2] == ['issue', 'list']:
    assert option('--label') == 'pocketpy-update' and option('--state') == 'all'
    print(json.dumps([{k: i[k] for k in option('--json').split(',')} for i in issues]))
elif arguments[:2] == ['issue', 'edit']:
    issue, = [i for i in issues if i['number'] == int(arguments[2])]
    issue.update(title=option('--title'), body=sys.stdin.read())
elif arguments[:2] == ['issue', 'create']:
    number = max([i['number'] for i in issues], default=0) + 1
    issues.append({'number': number, 'state': 'OPEN', 'title': option('--title'),
                   'body': sys.stdin.read()})
    print(f'https://github.com/owner/project/issues/{number}')
else:
    raise SystemExit(f'unexpected gh call: {arguments}')
store.write_text(json.dumps(issues))
'''


def step_script(name):
    text = WORKFLOW.read_text().split('      - name: ' + name + '\n', 1)[1]
    block = text.split('\n      - ', 1)[0].split('\n        run: ', 1)[1]
    if not block.startswith('|\n'):
        return block.split('\n', 1)[0]
    return '\n'.join(line[10:] for line in block.splitlines()[1:])


class PocketPyUpdateTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix='kipferl-pocketpy-update-')
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.project = self.root / 'project with spaces'
        self.vendor = self.project / 'pocketpy/vendor'
        self.vendor.mkdir(parents=True)
        (self.project / 'scripts').mkdir()
        for name in ('check-pocketpy-version.sh', 'pocketpy_update_issue.py'):
            shutil.copy2(ROOT / 'scripts' / name, self.project / 'scripts' / name)
        self.patcher = self.project / 'scripts/apply-pocketpy-patches.sh'
        self.patcher.write_text('#!/bin/sh\necho patched >> "$(dirname "$0")/../patched"\n')
        self.patcher.chmod(0o755)
        self.version = self.project / 'pocketpy/POCKETPY_VERSION'
        self.version.write_text('2.2.0\n')
        (self.vendor / 'pocketpy.c').write_text('our source\n')
        (self.vendor / 'pocketpy.h').write_text('our header\n')
        self.answers = self.root / 'answers'
        self.answers.mkdir()
        tools = self.root / 'tools'
        tools.mkdir()
        for name, source in (('curl', CURL), ('gh', GH)):
            (tools / name).write_text(f'#!{sys.executable}\n' + source)
            (tools / name).chmod(0o755)
        self.issues = self.root / 'issues.json'
        self.issues.write_text('[]')
        self.output = self.root / 'output'
        self.summary = self.root / 'summary'
        self.calls = self.root / 'calls'
        self.calls.touch()
        self.environment = {
            **{k: v for k, v in os.environ.items() if k not in ('GH_TOKEN', 'GITHUB_TOKEN')},
            'PATH': str(tools) + os.pathsep + os.environ['PATH'],
            'ANSWERS': str(self.answers), 'CURL_CALLS': str(self.calls),
            'ISSUES': str(self.issues), 'GITHUB_OUTPUT': str(self.output),
            'GITHUB_STEP_SUMMARY': str(self.summary), 'GITHUB_REPOSITORY': 'owner/project',
        }

    def release(self, tag):
        (self.answers / 'release.json').write_text(json.dumps({'tag_name': tag}))

    def assets(self, version, header_version=None):
        folder = self.answers / f'v{version}'
        folder.mkdir()
        (folder / 'pocketpy.c').write_text('#include "pocketpy.h"\nnew source\n')
        (folder / 'pocketpy.h').write_text(
            f'#define PK_VERSION\t\t"{header_version or version}"\n')

    def check(self, *arguments, **environment):
        return subprocess.run(
            [str(self.project / 'scripts/check-pocketpy-version.sh'), *arguments],
            env={**self.environment, **environment}, capture_output=True, text=True, check=False)

    def assert_vendor_unchanged(self):
        self.assertEqual(self.version.read_text(), '2.2.0\n')
        self.assertEqual((self.vendor / 'pocketpy.c').read_text(), 'our source\n')
        self.assertEqual((self.vendor / 'pocketpy.h').read_text(), 'our header\n')
        self.assertEqual(sorted(p.name for p in (self.project / 'pocketpy').iterdir()),
                         ['POCKETPY_VERSION', 'vendor'])
        self.assertFalse((self.project / 'patched').exists())

    def weekly_run(self):
        """Run the steps of the workflow as GitHub does and return the failed step."""
        self.output.write_text('')
        environment = {**self.environment, 'GH_TOKEN': TOKEN}
        steps = [('Check for new PocketPy version', ['bash', '-e', '-c'], None),
                 ('Open or change the update issue', ['bash', '-e', '-o', 'pipefail', '-c'], 'true'),
                 ('Summary', ['bash', '-e', '-c'], None)]
        for name, shell, needed in steps:
            outputs = dict(line.split('=', 1) for line in self.output.read_text().splitlines())
            if needed is not None and outputs.get('update_available') != needed:
                continue
            environment.update(CURRENT_VERSION=outputs.get('current', ''),
                               LATEST_VERSION=outputs.get('latest', ''))
            result = subprocess.run([*shell, step_script(name)], cwd=self.project, env=environment,
                                    capture_output=True, text=True, check=False)
            if result.returncode != 0:
                return name
        return None

    def set_issues(self, *issues):
        self.issues.write_text(json.dumps(
            [{'number': n, 'state': s, 'title': t, 'body': 'old'} for n, s, t in issues]))

    def titles(self):
        return [(i['number'], i['state'], i['title']) for i in json.loads(self.issues.read_text())]

    # The check

    def test_same_and_older_versions_are_no_update(self):
        for tag in ('v2.2.0', '2.2.0', 'v2.1.9', 'v1.99.99'):
            with self.subTest(tag=tag):
                self.release(tag)
                self.output.write_text('')
                self.assertEqual(self.check().returncode, 0)
                self.assertIn('update_available=false\n', self.output.read_text())

    def test_newer_versions_compare_by_number(self):
        self.version.write_text('2.9.9\n')
        for tag in ('v2.9.10', 'v2.10.0', 'v3.0.0'):
            with self.subTest(tag=tag):
                self.release(tag)
                self.output.write_text('')
                self.assertEqual(self.check().returncode, 1)
                self.assertEqual(self.output.read_text(),
                                 f'current=2.9.9\nlatest={tag[1:]}\nupdate_available=true\n')

    def test_answers_without_a_version_fail_with_their_own_code(self):
        answers = [None, '', 'not json', '[]', '{}', '{"message": "API rate limit exceeded"}',
                   '{"tag_name": null}', '{"tag_name": 221}']
        answers += [json.dumps({'tag_name': tag}) for tag in
                    ('', 'null', 'vnull', 'nightly', 'v2.3', 'v2.3.0-rc1', 'v2.3.0\nx=1', 'v2.03.0')]
        for answer in answers:
            with self.subTest(answer=answer):
                path = self.answers / 'release.json'
                path.unlink(missing_ok=True)
                if answer is not None:
                    path.write_text(answer)
                result = self.check('--update')
                self.assertEqual(result.returncode, 2, result.stdout)
                self.assertRegex(result.stderr, r'(?m)^error: .*(GitHub|release)')
                self.assertFalse(self.output.exists())
                self.assert_vendor_unchanged()

    def test_wrong_usage_and_broken_version_file_fail(self):
        self.release('v2.2.1')
        self.assertEqual(self.check('--upgrade').returncode, 2)
        self.version.write_text('null\n')
        self.assertEqual(self.check().returncode, 2)
        self.version.unlink()
        self.assertEqual(self.check().returncode, 2)

    def test_token_reaches_the_api_but_not_the_arguments(self):
        self.release('v2.2.0')
        self.assertEqual(self.check(GH_TOKEN=TOKEN).returncode, 0)
        arguments, header = json.loads(self.calls.read_text())
        self.assertEqual(header, f'Authorization: Bearer {TOKEN}\n')
        self.assertNotIn(TOKEN, ' '.join(arguments))

    # The update

    def test_update_replaces_the_vendored_files(self):
        self.release('v2.2.1')
        self.assets('2.2.1')
        result = self.check('--update')
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.version.read_text(), '2.2.1\n')
        self.assertIn('new source', (self.vendor / 'pocketpy.c').read_text())
        self.assertIn('2.2.1', (self.vendor / 'pocketpy.h').read_text())
        self.assertTrue((self.project / 'patched').exists())

    def test_failed_download_leaves_the_vendored_files(self):
        self.release('v2.2.1')
        self.assets('2.2.1')
        for name in ('pocketpy.h', 'pocketpy.c'):
            with self.subTest(missing=name):
                asset = self.answers / 'v2.2.1' / name
                content = asset.read_bytes()
                asset.unlink()
                result = self.check('--update')
                self.assertEqual(result.returncode, 2)
                self.assertIn(f'cannot download {name}', result.stderr)
                self.assert_vendor_unchanged()
                asset.write_text('<html>an error page</html>')
                self.assertEqual(self.check('--update').returncode, 2)
                self.assert_vendor_unchanged()
                asset.write_bytes(content)

    def test_update_rejects_the_header_of_another_version(self):
        self.release('v2.2.1')
        self.assets('2.2.1', header_version='2.2.0')
        self.assertEqual(self.check('--update').returncode, 2)
        self.assert_vendor_unchanged()

    def test_failed_patch_fails_the_update(self):
        self.release('v2.2.1')
        self.assets('2.2.1')
        self.patcher.write_text('#!/bin/sh\nexit 1\n')
        result = self.check('--update')
        self.assertEqual(result.returncode, 2)
        self.assertIn('not every patch applies', result.stderr)

    # The issues of the weekly run

    def test_first_update_opens_one_issue(self):
        self.release('v2.2.1')
        for _ in range(2):
            self.assertIsNone(self.weekly_run())
            self.assertEqual(self.titles(), [(1, 'OPEN', 'Update PocketPy to v2.2.1')])
        body = json.loads(self.issues.read_text())[0]['body']
        self.assertIn('**Current version:** v2.2.0\n**Latest version:** v2.2.1\n', body)

    def test_declined_version_stays_closed(self):
        self.set_issues((83, 'CLOSED', 'Update PocketPy to v2.2.1'))
        before = self.issues.read_text()
        self.release('v2.2.1')
        self.assertIsNone(self.weekly_run())
        self.assertEqual(self.issues.read_text(), before)
        self.assertIn('declined', self.summary.read_text())

    def test_version_after_a_declined_one_opens_an_issue(self):
        declined = (83, 'CLOSED', 'Update PocketPy to v2.2.1')
        self.set_issues(declined)
        self.release('v2.2.10')
        self.assertIsNone(self.weekly_run())
        self.assertEqual(self.titles(), [declined, (84, 'OPEN', 'Update PocketPy to v2.2.10')])

    def test_open_issue_moves_to_the_newer_version(self):
        self.set_issues((83, 'OPEN', 'Update PocketPy to v2.2.1'))
        self.release('v2.3.0')
        self.assertIsNone(self.weekly_run())
        self.assertEqual(self.titles(), [(83, 'OPEN', 'Update PocketPy to v2.3.0')])
        self.assertIn('v2.3.0', json.loads(self.issues.read_text())[0]['body'])

    def test_open_issue_for_a_newer_version_is_not_changed_back(self):
        newer = (83, 'OPEN', 'Update PocketPy to v2.4.0')
        self.set_issues(newer)
        self.release('v2.3.0')
        self.assertIsNone(self.weekly_run())
        self.assertEqual(self.titles(), [newer])

    def test_unrelated_and_broken_titles(self):
        unrelated = (90, 'OPEN', 'PocketPy update breaks 2.2.1')
        self.set_issues((83, 'OPEN', 'Update PocketPy to v2.2.1'),
                        (85, 'OPEN', 'Update PocketPy to vnull'), unrelated)
        self.release('v2.2.2')
        self.assertIsNone(self.weekly_run())
        self.assertEqual(self.titles(), [(83, 'OPEN', 'Update PocketPy to v2.2.2'),
                                         (85, 'OPEN', 'Update PocketPy to vnull'), unrelated])

    def test_answer_without_a_version_fails_the_run_and_opens_nothing(self):
        for answer in (None, '{"message": "API rate limit exceeded"}'):
            with self.subTest(answer=answer):
                if answer is not None:
                    (self.answers / 'release.json').write_text(answer)
                self.assertEqual(self.weekly_run(), 'Check for new PocketPy version')
                self.assertEqual(self.titles(), [])

    def test_failed_issue_request_fails_the_run(self):
        self.release('v2.2.1')
        self.issues.write_text('broken')
        self.assertEqual(self.weekly_run(), 'Open or change the update issue')


if __name__ == '__main__':
    unittest.main()
