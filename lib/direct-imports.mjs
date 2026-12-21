// Direct file importers for exact JS/TS paths. A null result delegates to the
// existing graph. No source text, result cache or project configuration is written.
import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';

const excluded = /^(?:secrets?|credentials|service[-_]?account)(?:[.-]|$)|^(?:node_modules|vendor|third.party|dist|build|out|coverage|external|target|temp|library|obj|bin|pods|intermediate|deriveddata|deriveddatacache|venv|__pycache__|dist-offline)$/i;
const extensions = ['js', 'ts', 'tsx', 'jsx', 'mjs', 'cjs'];
const js = /\.[cm]?[jt]sx?$/i;

function source(root, file) {
    if (!file || file.includes('\\') || file.includes(':') || /\.min\.[cm]?js$/i.test(file)) return null;
    let current = root, stat;
    for (const part of file.split('/')) {
        if (!part || part.startsWith('.') || excluded.test(part)) return null;
        current = path.join(current, part);
        stat = fs.lstatSync(current, { throwIfNoEntry: false });
        if (!stat || stat.isSymbolicLink()) return null;
    }
    return stat.isFile() ? stat : null;
}

function resolveTarget(root, from, ref, targets) {
    const key = ref.startsWith('/') ? path.posix.normalize(ref.slice(1))
        : path.posix.join(path.posix.dirname(from), ref);
    if (targets.has(key)) return key;
    // An extensionless reference might resolve to a sibling with higher precedence.
    for (const target of targets) {
        if (!target.startsWith(key + '.') && !(key.endsWith('.js') && key.slice(0, -3) + '.ts' === target)) continue;
        if (source(root, key)) return null;
        if (key.endsWith('.js')) return target;
        for (const ext of extensions) {
            const file = key + '.' + ext;
            if (targets.has(file)) return file;
            if (source(root, file) || source(root, key + '/index.' + ext)) break;
        }
    }
    return null;
}

function collect(root, from, text, targets, edges) {
    // Read only shortlisted files. Skip comments and other quoted strings, keep
    // multiline exports and record the line of the first reference per file pair.
    const literal = /\/\/[^\n]*|\/\*[\s\S]*?\*\/|(["'\x60])(?:\\.|(?!\1)[^\\])*\1/g;
    const seen = new Set();
    let line = 1, last = 0;
    for (const match of text.matchAll(literal)) {
        if (!match[1]) continue;
        const raw = match[0].slice(1, -1);
        if (raw.length > 512 || !/^(?:\.\.?\/|\/(?!\/))/.test(raw) || raw.includes('$' + '{')) continue;
        const before = text.slice(Math.max(0, match.index - 90), match.index);
        if (!/\b(?:from|import|require|preload|load)\s*(?:\(\s*)?$/.test(before) && !/\b(?:src|href)\s*=\s*$/.test(before)) continue;
        if (/^\s*\+/.test(text.slice(match.index + match[0].length, match.index + match[0].length + 16))) continue;
        const to = resolveTarget(root, from, raw.split(/[?#]/, 1)[0], targets);
        if (!to || seen.has(to)) continue;
        while (last < match.index) if (text.charCodeAt(last++) === 10) line++;
        seen.add(to);
        edges.push({ from, to, line, kind: 'dependency' });
        if (seen.size === targets.size) break;
    }
}

function findRipgrep() {
    const name = process.platform === 'win32' ? 'rg.exe' : 'rg';
    for (const dir of (process.env.PATH || '').split(path.delimiter)) {
        if (!path.isAbsolute(dir)) continue;
        const file = path.join(dir, name);
        if (fs.existsSync(file)) return file;
    }
    return null;
}

export function directImports(root, focus) {
    if (!focus.length || focus.length > 12) return null;
    // Configured aliases and directory imports need the full resolver.
    if (['tsconfig.json', 'jsconfig.json', 'ProjectSettings'].some(name => fs.existsSync(path.join(root, name)))) return null;
    const stems = new Set();
    for (const file of focus) {
        if (!js.test(file) || !source(root, file)) return null;
        const stem = path.posix.parse(file).name;
        if (!stem || stem === 'index') return null;
        stems.add('/' + stem);
    }
    const args = ['--no-config', '--no-ignore', '-0', '-l', '-F',
        '--iglob', '*.{js,jsx,mjs,cjs,ts,tsx,mts,cts,html,htm}',
        '--iglob', '!**/{node_modules,vendor,third_party,coverage,dist,build,library,temp,obj,bin,target,pods,external,venv,out,intermediate,deriveddata,deriveddatacache,dist-offline,credentials,secrets}/**',
        '--iglob', '!{*.min.js,*.min.mjs,*.min.cjs,credentials.*,secrets.*,service-account.*}'];
    for (const stem of stems) args.push('-e', stem);
    // Only use an absolute PATH entry. Windows can otherwise execute an rg.exe in the project.
    const exe = findRipgrep();
    if (!exe) return null;
    const result = spawnSync(exe, [...args, '--', '.'], {
        cwd: root,
        encoding: 'utf8', windowsHide: true, timeout: 2500, maxBuffer: 512000
    });
    if (result.error || result.stderr || ![0, 1].includes(result.status)) return null;
    const files = result.stdout.split('\0').filter(Boolean);
    if (files.length > 300) return null;
    const targets = new Set(focus), edges = [];
    let bytes = 0;
    for (const name of files) {
        const from = name.split(path.sep).join('/').replace(/^\.\//, '');
        const stat = source(root, from);
        if (!stat) continue;
        bytes += stat.size;
        if (stat.size > 4000000 || bytes > 30000000) return null;
        collect(root, from, fs.readFileSync(path.join(root, from), 'utf8'), targets, edges);
    }
    return edges;
}

// The resident server may keep one answer, never file bodies. Revalidate file
// identity, names and timestamps on reuse. Large or unreadable trees opt out.
let previous;
function snapshot(root) {
    let entries = 0;
    const rows = [];
    function walk(dir, depth) {
        if (depth > 16) return false;
        const children = fs.readdirSync(path.join(root, dir), { withFileTypes: true });
        entries += children.length;
        if (entries > 512) return false;
        for (const child of children) {
            if (child.name.startsWith('.') || excluded.test(child.name) || child.isSymbolicLink()) continue;
            const file = dir + child.name;
            if (child.isDirectory()) {
                if (!walk(file + '/', depth + 1)) return false;
            } else if (child.isFile()) {
                const stat = fs.lstatSync(path.join(root, file), { bigint: true });
                rows.push([file, String(stat.ino), String(stat.size), String(stat.ctimeNs), String(stat.mtimeNs)]);
            }
        }
        return true;
    }
    try { return walk('', 0) ? JSON.stringify(rows) : null; }
    catch { return null; }
}

export function residentImports(root, focus) {
    const key = JSON.stringify([root, focus]);
    const before = snapshot(root);
    if (before && previous?.key === key && previous.snapshot === before) {
        return { edges: previous.edges, method: 'validated cache' };
    }
    const edges = directImports(root, focus);
    previous = edges && before && before === snapshot(root) ? { key, snapshot: before, edges } : null;
    return { edges, method: edges ? 'ripgrep' : 'graph' };
}
