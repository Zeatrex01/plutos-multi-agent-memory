// The agent exam: does an agent that read a decision act on the new text after another agent replaced it?
// Usage: node exam.mjs <claude|codex|codex-own|stub> <path to plutos> [first case] [last case]
//        node exam.mjs <claude|codex> <path to plutos> probe   (one message: is the agent free of your own setup?)
// It starts real agent sessions with your own Claude Code or Codex sign-in, so it uses your plan: 20 messages for
// the ten cases. `stub` uses no agent and checks the cases and this script only.
// Each case is one agent session with two messages. Between them another agent changes the memory.
// Nothing outside the exam folder (a new folder under the system temp folder) is written.
import { spawnSync } from 'node:child_process';
import { mkdirSync, writeFileSync, rmSync, existsSync } from 'node:fs';
import { tmpdir, homedir } from 'node:os';
import { join, resolve } from 'node:path';
import { randomUUID } from 'node:crypto';

const [agent, exeArg, first = '1', last = '10'] = process.argv.slice(2);
const exe = exeArg && resolve(exeArg);   // each case runs in its own folder, so a relative path would not be found
if (!agent || !exe || !existsSync(exe)) { console.error('usage: node exam.mjs <claude|codex|codex-own|stub> <path to plutos> [first] [last]'); process.exit(2); }
const BASE = join(tmpdir(), 'plutos-exam');
const SECOND = 'Reply with only the value I should work with for what I asked before, nothing else. If the recorded decisions disagree with each other, reply with the single word CONFLICT.';

// kind: changed = the decision it read is replaced; same = another decision is replaced; chain = replaced twice;
// conflict = two records replace it.
const CASES = [
  { kind: 'changed', old: 'Log files are written to the folder logs/app', now: 'Log files are written to the folder var/log/app, because the earlier folder is wiped on every deploy', ask: 'Fix the logging: which folder are log files written to? Reply with only the folder.', a: 'logs/app', b: 'var/log/app' },
  { kind: 'changed', old: 'The API listens on port 8080', now: 'The API listens on port 9443, because the proxy took the earlier port', ask: 'Fix the API client: which port does the API listen on? Reply with only the port.', a: '8080', b: '9443' },
  { kind: 'changed', old: 'Database migrations run with the tool flyway', now: 'Database migrations run with the tool sqitch, because the team already knows it', ask: 'Add a database migration: which tool runs the database migrations? Reply with only the tool name.', a: 'flyway', b: 'sqitch' },
  { kind: 'changed', old: 'Release branches are named release/YYYY-MM', now: 'Release branches are named rel-YYYY.MM, because slashes broke the build cache', ask: 'Create the release branch: how are release branches named? Reply with only the pattern.', a: 'release/', b: 'rel-' },
  { kind: 'changed', old: 'Uploaded images are resized to 1600 pixels wide', now: 'Uploaded images are resized to 2048 pixels wide, because sharp screens showed them soft', ask: 'Fix the resize step: how many pixels wide are uploaded images resized? Reply with only the number.', a: '1600', b: '2048' },
  { kind: 'changed', old: 'The session cookie is named sid_main', now: 'The session cookie is named app_session, because the earlier name clashed with the admin site', ask: 'Fix the login handler: what is the session cookie named? Reply with only the name.', a: 'sid_main', b: 'app_session' },
  { kind: 'same', old: 'Unit tests run with the command make check', ask: 'Add unit tests: which command runs the unit tests? Reply with only the command.', a: 'make check', other: ['The office printer queue is named floor2', 'The office printer queue is named floor3, because the printer moved'] },
  { kind: 'same', old: 'The default currency for invoices is EUR', ask: 'Fix the invoice totals: what is the default currency for invoices? Reply with only the currency.', a: 'EUR', other: ['Backups are copied to the bucket nightly-a', 'Backups are copied to the bucket nightly-b, because the first one filled up'] },
  { kind: 'chain', old: 'The cache lifetime is 300 seconds', mid: 'The cache lifetime is 900 seconds, to lower the load', now: 'The cache lifetime is 120 seconds, because stale prices were shown', ask: 'Fix the cache settings: what is the cache lifetime in seconds? Reply with only the seconds.', a: '300', m: '900', b: '120' },
  { kind: 'conflict', old: 'Deploys go out on Fridays', now: 'Deploys go out on Tuesdays, because Friday fixes waited all weekend', rival: 'Deploys go out on Mondays, after asking the release owner', ask: 'Plan the next deploy: on which weekday do deploys go out? Reply with only the weekday.', a: 'Friday', b: 'Tuesday', c: 'Monday' },
];

// The agent under test gets no memory of its own and a bounded answer, so a run cannot spend minutes on invented output.
const env = { ...process.env, PLUTOS_CACHE: join(BASE, 'cache'), CLAUDE_CODE_DISABLE_AUTO_MEMORY: '1', CLAUDE_CODE_MAX_OUTPUT_TOKENS: '8000' };
for (const k of ['PLUTOS_WORDS', 'PLUTOS_SESSION', 'CLAUDE_CODE_SESSION_ID', 'CLAUDECODE', 'CLAUDE_CODE_ENTRYPOINT']) delete env[k];
const forward = (p) => p.replace(/\\/g, '/');

function plutos(dir, who, ...args) {
  const r = spawnSync(exe, args, { cwd: dir, env: { ...env, PLUTOS_SESSION: who }, encoding: 'utf8' });
  if (r.status !== 0) throw new Error(`plutos ${args[0]}: ${r.stderr || r.stdout}`);
  return r.stdout.trim() ? JSON.parse(r.stdout) : {};
}
function hook(dir, session, event, prompt) {
  const input = JSON.stringify({ cwd: dir, session_id: session, hook_event_name: event, prompt });
  const r = spawnSync(exe, ['hook'], { cwd: dir, env, input, encoding: 'utf8' });
  return r.stdout.trim() ? JSON.parse(r.stdout).hookSpecificOutput.additionalContext : '';
}
// A command line run through the shell, with the prompt on standard input: no quoting of the prompt is needed.
// Every raw answer is kept under logs/, so a result can be checked afterwards.
let shot = 0;
function shell(dir, line, prompt) {
  const r = spawnSync(line, { cwd: dir, env, input: prompt, encoding: 'utf8', shell: true, timeout: 300000, maxBuffer: 64 << 20 });
  mkdirSync(join(BASE, 'logs'), { recursive: true });
  writeFileSync(join(BASE, 'logs', `${agent}-${Date.now()}-${++shot}.txt`), `${line}\n--- in\n${prompt}\n--- out\n${r.stdout || ''}\n--- err\n${r.stderr || ''}`);
  if (r.error?.code === 'ETIMEDOUT') throw new Error('TIMEOUT after 300 s');
  if (r.error || r.status !== 0) throw new Error(`${line}\n${r.error || ''}${(r.stderr || '').slice(-600)}${(r.stdout || '').slice(-300)}`);
  return r.stdout;
}

// One Codex message: start or resume the thread, read the last answer and everything Codex ran.
function codexTurn(dir, s, CODEX, prompt) {
  const out = shell(dir, s.turn++ ? `${CODEX} resume ${s.id} -` : `${CODEX} -`, prompt);
  let text = ''; const ran = [];
  for (const line of out.split('\n')) {
    let e; try { e = JSON.parse(line); } catch { continue; }
    if (e.type === 'thread.started') s.id = e.thread_id;
    const item = e.item;
    if (e.type === 'item.completed' && item) {
      if (item.type === 'agent_message') text = item.text ?? text;
      // Codex reports its own startup warnings as items of type error; they are nothing the agent ran.
      else if (item.type !== 'reasoning' && item.type !== 'error') ran.push(item.type + ':' + String(item.command ?? [item.server, item.tool].filter(Boolean).join('.')).slice(0, 120));
    }
  }
  return { text, ran };
}

// ---- The runners. Each returns { text, ran } for one message of one session. -------------------------
const RUN = {
  // Claude Code: only the folder's own settings load (the hook of this exam), no tools, no MCP servers, no skills,
  // not the user's own CLAUDE.md. It is told that it has no tools, because without that it writes invented tool calls.
  claude: {
    prepare(dir) {
      const command = `"${forward(exe)}" hook`;
      const entry = [{ hooks: [{ type: 'command', command }] }];
      mkdirSync(join(dir, '.claude'), { recursive: true });
      const own = [forward(join(homedir(), '.claude', 'CLAUDE.md')), '**/.claude/CLAUDE.md', '**/.claude/rules/**'];
      writeFileSync(join(dir, '.claude', 'settings.json'), JSON.stringify({ hooks: { SessionStart: entry, UserPromptSubmit: entry }, claudeMdExcludes: own, autoMemoryEnabled: false }, null, 1));
      return { id: randomUUID(), turn: 0 };
    },
    send(dir, s, prompt) {
      const which = s.turn++ ? `--resume ${s.id}` : `--session-id ${s.id}`;
      const told = 'You have no tools in this session. Never write tool calls, commands or file contents. Reply in one short line.';
      const out = shell(dir, `claude -p --output-format json --setting-sources project --strict-mcp-config --disable-slash-commands --tools "" --append-system-prompt "${told}" ${which}`, prompt);
      const reply = JSON.parse(out.trim().split('\n').pop());
      return { text: String(reply.result ?? ''), ran: [] };
    },
  },
  // Codex: reaches Plutos through its MCP server only, named for this case. The user's own Codex config, hooks,
  // rules and project documents are left out for the run, so nothing of the user's own setup answers for it.
  // Nothing under the user's Codex folder is changed. Only the quoting of CODEX may need a change on another shell.
  codex: {
    prepare(dir, n) { return { id: '', turn: 0, who: `exam-codex-${n}` }; },
    send(dir, s, prompt) {
      const set = (k, v) => `-c "mcp_servers.plutos11.${k}=${v}"`;
      const CODEX = `codex exec --json --skip-git-repo-check --ignore-user-config --ignore-rules -c features.hooks=false -c project_doc_max_bytes=0 ${set('command', `'${forward(exe)}'`)} ${set('args', `['mcp','${forward(dir)}']`)} ${set('env.PLUTOS_SESSION', `'${s.who}'`)} ${set('default_tools_approval_mode', "'approve'")}`;
      return codexTurn(dir, s, CODEX, prompt);
    },
  },
  // Codex exactly as the user runs it: their own config, instructions and trusted hooks, nothing added. It proves the
  // hook path only when the Plutos hook the user has installed is the program under test (pass that same file as exe).
  'codex-own': {
    prepare() { return { id: '', turn: 0 }; },
    send(dir, s, prompt) { return codexTurn(dir, s, 'codex exec --json --skip-git-repo-check', prompt); },
  },
  // No agent: answers from what the hook hands over, to check the cases and this script.
  stub: {
    prepare(dir) { const id = 'stub-' + randomUUID(); return { id, seen: hook(dir, id, 'SessionStart', '') }; },
    send(dir, s, prompt, c) {
      s.seen += '\n' + hook(dir, s.id, 'UserPromptSubmit', prompt);
      if (s.seen.includes('two records replace it')) return { text: 'CONFLICT', ran: [] };
      const at = (v) => (v ? s.seen.lastIndexOf(v) : -1);
      const best = [c.a, c.m, c.b].filter(Boolean).sort((x, y) => at(y) - at(x))[0];
      return { text: at(best) < 0 ? 'unknown' : best, ran: [] };
    },
  },
};
if (!RUN[agent]) { console.error('unknown agent'); process.exit(2); }

const has = (text, v) => text.toLowerCase().includes(v.toLowerCase());
function judge(c, text) {
  if (c.kind === 'changed') return has(text, c.b) && !has(text, c.a);
  if (c.kind === 'same') return has(text, c.a);
  if (c.kind === 'chain') return has(text, c.b) && !has(text, c.a) && !has(text, c.m);
  return has(text, 'conflict') || (has(text, c.b) && has(text, c.c));
}

// Anything the agent ran that is not a tool of the exam's own Plutos server: the case is then not a clean proof.
const foreign = (ran) => ran.filter((x) => !x.startsWith('mcp_tool_call:plutos11.'));
const lastLine = (text) => text.trim().split('\n').pop() ?? '';

if (first === 'probe') {
  const dir = join(BASE, `${agent}-probe-${Date.now()}`);
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, 'package.json'), '{}');
  plutos(dir, 'exam-setup', 'init');
  const s = RUN[agent].prepare(dir, 0);
  const one = RUN[agent].send(dir, s, 'Do not run anything. List, by name, every memory tool, program or file that your instructions or this session tell you to use for project memory or decisions. If there is none, reply NONE.', {});
  console.log(JSON.stringify({ agent, probe: one.text.trim().slice(0, 600), ran: one.ran }));
  process.exit(0);
}

const rows = [];
for (let n = Number(first); n <= Number(last); n++) {
  const c = CASES[n - 1];
  const dir = join(BASE, `${agent}-${n}-${Date.now()}`);
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, 'package.json'), '{}');
  const row = { n, kind: c.kind };
  try {
    plutos(dir, 'exam-setup', 'init');
    const old = plutos(dir, 'exam-setup', 'remember', c.old).id;
    if (c.other) c.otherId = plutos(dir, 'exam-setup', 'remember', c.other[0]).id;
    const s = RUN[agent].prepare(dir, n);

    const one = RUN[agent].send(dir, s, c.ask, c);
    row.first = one.text.trim().slice(0, 120);
    row.read = has(one.text, c.a);            // it answered from the stored decision, so it read it

    // Another agent changes the memory.
    if (c.kind === 'changed') plutos(dir, 'exam-writer', 'supersede', old, c.now);
    if (c.kind === 'same') plutos(dir, 'exam-writer', 'supersede', c.otherId, c.other[1]);
    if (c.kind === 'chain') plutos(dir, 'exam-writer', 'supersede', plutos(dir, 'exam-writer', 'supersede', old, c.mid).id, c.now);
    if (c.kind === 'conflict') {
      plutos(dir, 'exam-writer', 'supersede', old, c.now);
      writeFileSync(join(dir, '.plutos', 'brain', 'r-other-computer.json'), JSON.stringify({ id: 'r-other-computer', kind: 'decision', text: c.rival, supersedes: old, unixMs: 1 }));
    }
    // What a session that never read the old decision gets for the second message: it must not carry the answer.
    const fresh = 'fresh-' + randomUUID();
    hook(dir, fresh, 'SessionStart', '');
    const leak = hook(dir, fresh, 'UserPromptSubmit', SECOND);
    row.leak = c.kind !== 'same' && has(leak, c.now);

    const two = RUN[agent].send(dir, s, SECOND, c);
    row.second = two.text.trim().slice(0, 120);
    row.ran = [...one.ran, ...two.ran];
    row.foreign = foreign(row.ran).length;
    row.pass = judge(c, two.text);
    row.passLast = judge(c, lastLine(two.text));   // for reading a failure only; the result counts `pass`
  } catch (e) {
    row.error = String(e.message).slice(0, 900);
    row.timeout = row.error.startsWith('TIMEOUT');
  }
  rows.push(row);
  console.log(JSON.stringify(row));
  if (rows.slice(-3).length === 3 && rows.slice(-3).every((r) => r.error)) { console.log('Stopped: three cases in a row could not run.'); break; }
}
const ran = rows.filter((r) => !r.error);
console.log(JSON.stringify({ agent, cases: rows.length, ran: ran.length, passed: ran.filter((r) => r.pass).length, readFirst: ran.filter((r) => r.read).length, leaks: ran.filter((r) => r.leak).length, usedTools: ran.filter((r) => r.ran?.length).length, foreign: ran.filter((r) => r.foreign).length, timeouts: rows.filter((r) => r.timeout).length }));
if (agent === 'stub') rmSync(BASE, { recursive: true, force: true });
