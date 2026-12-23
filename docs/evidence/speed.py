"""Times Plutos on a memory of N records: a search, a write, the first search after it, and the hook.

    python3 speed.py /path/to/plutos 19000

Writes N made-up decision and session records into a new temporary project, then runs the program as a
user's shell would. Every number is the wall time of one whole program run, start to exit.
"""
import json, os, random, shutil, subprocess, sys, tempfile, time

program, count = os.path.abspath(sys.argv[1]), int(sys.argv[2])
base = tempfile.mkdtemp(prefix='plutos-speed-')
root = os.path.join(base, 'project')
brain = os.path.join(root, '.plutos', 'brain')
os.makedirs(brain)
open(os.path.join(root, 'package.json'), 'w').write('{}')
env = dict(os.environ, PLUTOS_CACHE=os.path.join(base, 'cache'))
env.pop('PLUTOS_WORDS', None)

random.seed(7)
AREA = 'payment login export invoice search upload report profile billing cache queue webhook token editor preview import archive backup notification dashboard'.split()
VERB = 'uses keeps drops retries limits rounds stores signs checks sorts merges splits hides shows logs caches batches queues encrypts validates'.split()
WHAT = 'one provider,two replicas,UTC timestamps,a daily job,the staging key,plain text,the legacy table,three retries,a feature flag,the admin role,a nightly export,signed cookies,the mobile client,short ids,soft deletes,a rate limit,the public API,a cron lock,the audit trail,small batches'.split(',')
WHY = 'because of the March outage,to keep costs low,after the audit,for the mobile release,until the migration ends,as the owner asked,to avoid double charges,for slow networks,after two failed attempts,to match the contract'.split(',')
for i in range(count):
    kind = 'session' if i % 10 == 9 else 'decision'
    text = f'The {random.choice(AREA)} {random.choice(AREA)} module {random.choice(VERB)} {random.choice(WHAT)} {random.choice(WHY)}, case {i}'
    record = f'r-{1700000000000000000 + i}-1-{i:016x}'
    json.dump({'id': record, 'kind': kind, 'text': text, 'unixMs': 1700000000000 + i}, open(os.path.join(brain, record + '.json'), 'w'))


def run(*args, stdin=None):
    start = time.time()
    done = subprocess.run([program, *args], cwd=root, env=env, capture_output=True, text=True, input=stdin)
    return time.time() - start, done


def event(prompt):
    return json.dumps({'cwd': root, 'session_id': 's1', 'hook_event_name': 'UserPromptSubmit', 'prompt': prompt})


first, _ = run('recall', 'invoice export retries')  # builds the index
search = min(run('recall', 'webhook token signs cookies')[0] for _ in range(5))
write, saved = run('remember', 'The zebra importer keeps giraffe ids apart from the okapi table')
after, found = run('recall', 'zebra giraffe okapi')
found = json.loads(found.stdout)['matches']
hook_task = min(run('hook', stdin=event('fix the invoice export, the retries fail'))[0] for _ in range(3))
hook_other = min(run('hook', stdin=event('thanks'))[0] for _ in range(3))
check = json.loads(run('check')[1].stdout)
print(json.dumps({
    'records': check['records'], 'unreadable': len(check['unreadable']),
    'index_build_s': round(first, 2), 'search_s': round(search, 3), 'write_s': round(write, 3),
    'first_search_after_write_s': round(after, 3),
    'new_record_is_first_result': bool(found) and found[0]['text'].startswith('The zebra'),
    'hook_on_a_task_s': round(hook_task, 3), 'hook_on_other_text_s': round(hook_other, 3),
    'program_bytes': os.path.getsize(program),
}, indent=1))
shutil.rmtree(base)
