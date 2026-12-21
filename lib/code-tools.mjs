// The code tools: plutos_code_lookup (listed by default) and plutos_usage (admin drawer, lib/drawers.mjs): two tools over data PLUT_OS already keeps, so a project
// does not need an external server for them.
// plutos_code_lookup answers "where is this, what
// does it use, what uses it" from the code graph and its declared symbols (lib/task-context.mjs,
// the index plutos_context_for_task already builds); plutos_usage reads the local Claude Code and Codex
// token ledger (lib/usage.mjs). Both only read. File-level, not call-level: who calls one
// function is beyond the scan, and the answer says so rather than guessing.
import { residentImports } from './direct-imports.mjs';
import { scanCodeGraph } from './graphify.mjs';
import { codeIndex } from './task-context.mjs';
import { readTokenUsage } from './usage.mjs';

export const CODE_TOOLS = [
  {
    name: "plutos_code_lookup",
    description: "PLUT_OS: Find a file or a declared symbol in this project's code and list what each match imports and what imports it. File-level. For just the direct importers of exact paths use importersOnly. Local only.",
    inputSchema: {
      type: "object",
      properties: {
        importersOnly: { type: "boolean", description: "Direct file importers only. Supply one exact project-relative path or an array of up to 12 paths." },
        query: { anyOf: [{type: "string"}, {type: "array", items: {type: "string"}, minItems: 1, maxItems: 12}], description: "A symbol name (exact, any case) or part of a file path, e.g. 'readBoard' or 'lib/board'." },
        limit: { type: "number", description: "Most matches to return (default 6, at most 20)." }
      },
      required: ["query"]
    }
  },
  {
    name: "plutos_usage",
    description: "PLUT_OS, Claude Code and Codex: token use of this project's sessions on this computer (totals per tool, the costliest sessions and models), read from local transcripts.",
    inputSchema: { type: "object", properties: {}, required: [] }
  }
];

const cap = (list, n) => list.length > n ? [...list.slice(0, n), `… ${list.length - n} more`] : list;

// → { matches: [{ file, via, symbols, uses, usedBy }], fileCount }
export function codeLookup(root, query, { limit = 6, importersOnly = false } = {}) {
  if (importersOnly) {
    const paths = Array.isArray(query) ? query : [query];
    if (!paths.length || paths.length > 12) throw new Error('Expected 1 to 12 paths.');
    if (paths.some(p => typeof p !== 'string' || !p || p.length > 512 || /[\\:\x00-\x1f]/.test(p)
        || p.split('/').some(part => !part || part.startsWith('.')))) {
      throw new Error('Expected project-relative paths with forward slashes.');
    }
    const focus = [...new Set(paths)];
    const { edges, method } = residentImports(root, focus);
    const graph = edges ? null : scanCodeGraph(root);
    const matches = focus.map(file => ({
      file,
      usedBy: edges ? edges.filter(e => e.to === file).map(e => e.from).sort()
        : [...new Set(graph.links.filter(e => e.target === file).map(e => e.source))].sort()
    }));
    return { matches, method };
  }
  if (Array.isArray(query)) throw new Error('Path arrays require importersOnly.');
  const q = String(query || '').trim();
  if (!q) throw new Error('query is required.');
  const max = Math.min(Math.max(Number(limit) || 6, 1), 20);
  const index = codeIndex(root);
  const found = new Map();
  for (const file of index.declaredBy.get(q) || index.declaredByLower.get(q.toLowerCase()) || []) found.set(file, `declares ${q}`);
  // Path matches nearest first: the file itself (with or without its extension), then a file
  // whose name starts with the query, then any path containing it, shortest first.
  const needle = q.toLowerCase().replace(/\\/g, '/');
  const rankPath = f => { const l = f.toLowerCase(), bare = l.replace(/\.[^./]+$/, '');
    return l === needle || bare === needle || bare.endsWith('/' + needle) ? 0 : l.split('/').pop().startsWith(needle.split('/').pop()) ? 1 : 2; };
  const byPath = index.files.filter(f => !found.has(f) && f.toLowerCase().includes(needle))
    .sort((a, b) => rankPath(a) - rankPath(b) || a.length - b.length);
  for (const file of byPath) { if (found.size >= max) break; found.set(file, 'path'); }
  const matches = [...found].slice(0, max).map(([file, via]) => ({
    file, via,
    symbols: cap(index.symbolsOf.get(file) || [], 12),
    uses: cap([...(index.deps.get(file) || [])].sort(), 10),
    usedBy: cap([...(index.users.get(file) || [])].sort(), 10)
  }));
  return { matches, fileCount: index.fileCount };
}

export function formatCodeLookup(query, result) {
  if (result.method) {
    const rows = result.matches.map(m => m.file + ': ' + (cap(m.usedBy, 32).join(', ') || 'no resolved importers'));
    return ['Static file importers (' + result.method + ')', ...rows].join('\n');
  }
  if (!result.matches.length) return `No file or declared symbol matches "${query}" in ${result.fileCount} scanned files. Try part of a path, or plutos_context_for_task with the task in words.`;
  const lines = [`${result.matches.length} match(es) for "${query}" (file-level; who calls a single function is not tracked):`];
  for (const m of result.matches) {
    lines.push(`- ${m.file} (${m.via})`);
    if (m.symbols.length) lines.push(`  declares: ${m.symbols.join(', ')}`);
    lines.push(`  uses: ${m.uses.join(', ') || 'no resolved imports'}`);
    lines.push(`  used by: ${m.usedBy.join(', ') || 'no resolved importers'}`);
  }
  return lines.join('\n');
}

const work = t => (t.output || 0) + (t.thinking || 0);
const fmt = n => n >= 1e6 ? `${(n / 1e6).toFixed(1)}M` : n >= 1e3 ? `${Math.round(n / 1e3)}K` : String(n);

export function usageSummary(root) {
  const u = readTokenUsage(root, { onlyProject: true });
  if (!u.available) return 'No Claude Code or Codex session records on this computer, so there is nothing to count.';
  const project = u.projects.find(p => p.current);
  if (!project) return 'No Claude Code or Codex session for this project on this computer.';
  const sessions = u.sessions.filter(s => s.project === project.name).slice(0, 5);
  const lines = [
    `This project's Claude Code and Codex sessions on this computer: ${fmt(work(project))} output+thinking tokens, ${fmt(project.input || 0)} input, ${fmt(project.cacheRead || 0)} cache reads, ${project.calls || 0} calls.`,
    ...(sessions.length ? ['Costliest sessions:', ...sessions.map(s => `- ${s.id.slice(0, 8)} ${String(s.started).slice(0, 10)}: ${fmt(work(s))}`)] : []),
    ...(u.clients.length > 1 ? [`By tool: ${u.clients.map(c => `${c.name} ${fmt(work(c))} (${c.calls} calls)`).join(', ')}.`] : []),
    `Models on this computer: ${u.models.slice(0, 4).map(m => `${m.name} ${fmt(work(m))}`).join(', ') || 'none'}.`,
    `Window: last ${u.sinceDays} days. Only Claude Code and Codex are counted; Antigravity is not.` + (u.truncated ? ' Some transcripts were too large to read.' : '')
  ];
  return lines.join('\n');
}
