"""Runs the retrieval part of LongMemEval-S against `plutos notes`.

    python3 longmemeval.py /path/to/plutos longmemeval_s_cleaned.json [all|user]

The data set is not ours: get longmemeval_s_cleaned.json from the LongMemEval authors
(https://github.com/xiaowu0162/LongMemEval). For each of its 500 questions the script writes the question's
own chat sessions as Markdown notes, one file per session, asks the question with `plutos notes`, and checks
whether a session that holds the answer is among the first five results. No language model answers
anything: this measures finding the right note, not answering the question. `user` keeps only the user's
turns of each session.
"""
import json, os, re, shutil, subprocess, sys, tempfile, time
from multiprocessing import Pool

program, data = os.path.abspath(sys.argv[1]), sys.argv[2]
mode = sys.argv[3] if len(sys.argv) > 3 else 'all'
work = tempfile.mkdtemp(prefix='plutos-longmemeval-')


def one(q):
    folder = os.path.join(work, q['question_id'])
    os.makedirs(folder)
    for session, turns in zip(q['haystack_session_ids'], q['haystack_sessions']):
        text = '\n\n'.join(t['content'] for t in turns if mode == 'all' or t['role'] == 'user')
        # A chat turn may hold Markdown headings and code fences; flatten them so one session is one section.
        text = re.sub(r'(?m)^(\s*)#', r'\1 •', text).replace('```', '')
        open(os.path.join(folder, session + '.md'), 'w').write('# note\n' + text + '\n')
    start = time.time()
    done = subprocess.run([program, 'notes', folder, q['question']], capture_output=True, text=True)
    took = time.time() - start
    try:
        got = [m['file'][:-3] for m in json.loads(done.stdout)['matches']]
    except Exception:
        got = []
    shutil.rmtree(folder)
    gold = set(q['answer_session_ids'])
    return q['question_type'], bool(gold & set(got[:1])), bool(gold & set(got[:5])), gold <= set(got[:5]), took


if __name__ == '__main__':
    questions = json.load(open(data))
    with Pool(4) as pool:
        rows = pool.map(one, questions, chunksize=4)
    n = len(rows)
    share = lambda column, part=rows: round(sum(r[column] for r in part) / len(part), 3)
    print(json.dumps({
        'mode': mode, 'questions': n, 'answer_session_first': share(1), 'answer_session_in_first_5': share(2),
        'all_answer_sessions_in_first_5': share(3), 'seconds_per_question': round(sum(r[4] for r in rows) / n, 3),
        'by_question_type': {t: share(2, [r for r in rows if r[0] == t]) for t in sorted({r[0] for r in rows})},
    }, indent=1))
    shutil.rmtree(work)
