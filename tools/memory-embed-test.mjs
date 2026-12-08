#!/usr/bin/env node
// The optional Ollama embedding ranking (lib/memory-embed.mjs, lib/memory.mjs findMemoryHybrid)
// and the OpenCode client row (lib/connect.mjs). A fake Ollama on localhost answers /api/embed with
// a tiny concept vector, so the test needs no model. Temp projects only.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import http from 'node:http';
import path from 'node:path';

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'plutos-memory-embed-'));
process.env.PLUTOS_HOME = path.join(tmp, 'hub');
delete process.env.PLUTOS_EMBED_MODEL;
const { recordDecisions, normalizeDecided } = await import('../lib/context.mjs');
const { findMemory, findMemoryHybrid } = await import('../lib/memory.mjs');
const { embedConfig, setEmbedConfig, fuseRankings, standoutBar, queryText, recordText, cosine, embedCachePath, embedConfigPath } = await import('../lib/memory-embed.mjs');
const { findClient, configEntry, wireClient, isWired, snippet, opencodePrivacyNotice } = await import('../lib/connect.mjs');

let passed = 0;
const check = async (name, fn) => { await fn(); passed++; console.log(`  ok  ${name}`); };

// Concepts the fake model "understands": a word in any of the lists lights that dimension.
const CONCEPTS = [['payment', 'stripe', 'paddle', 'ödeme', 'billing', 'money', 'para'], ['upload', 'file', 'dosya', 'limit'], ['deploy', 'server', 'sunucu']];
const vec = (text) => CONCEPTS.map(words => words.some(w => String(text).toLowerCase().includes(w)) ? 1 : 0.05);
let calls = 0;
const server = http.createServer((req, res) => {
    let body = '';
    req.on('data', c => { body += c; });
    req.on('end', () => {
        calls++;
        const { model, input } = JSON.parse(body || '{}');
        if (req.url !== '/api/embed' || model !== 'fake-embed') { res.writeHead(404); res.end('{"error":"model not found"}'); return; }
        res.writeHead(200, { 'content-type': 'application/json' });
        res.end(JSON.stringify({ embeddings: input.map(vec) }));
    });
});
await new Promise(r => server.listen(0, '127.0.0.1', r));
const url = `http://127.0.0.1:${server.address().port}`;
const env = (extra = {}) => ({ PLUTOS_OLLAMA_URL: url, ...extra });

try {
    const root = path.join(tmp, 'project');
    fs.mkdirSync(path.join(root, 'docs', 'handoff'), { recursive: true });
    fs.mkdirSync(path.join(root, '.plutos'), { recursive: true });
    fs.writeFileSync(path.join(root, '.plutos', 'plutos-launch.mjs'), '// launcher\n');
    recordDecisions(root, normalizeDecided([
        'Use Paddle for payments: the merchant account already exists.',
        'Deploys go to the staging server first, never straight to production.'
    ]), { ai: 'test' });
    const query = 'para nasıl alınıyor';   // no keyword overlaps the Paddle record

    await check('with no model named the hybrid find is the keyword find, unchanged', async () => {
        assert.equal(embedConfig(root, {}).on, false);
        const plain = findMemory(root, query);
        const hybrid = await findMemoryHybrid(root, query, { env: {} });
        const strip = ({ index, ...rest }) => rest;   // index timing differs between two runs
        assert.deepEqual(strip(hybrid), strip(plain));
        assert.equal(calls, 0, 'Ollama is never called');
    });

    await check('a named model that is not running leaves the keyword answer and one note', async () => {
        const hybrid = await findMemoryHybrid(root, 'payments Paddle merchant', { env: { PLUTOS_EMBED_MODEL: 'fake-embed', PLUTOS_OLLAMA_URL: 'http://127.0.0.1:9' } });
        const plain = findMemory(root, 'payments Paddle merchant');
        assert.deepEqual(hybrid.cards, plain.cards);
        assert.ok(hybrid.semantic?.error, JSON.stringify(hybrid.semantic));
    });

    await check('with the model, a record the keywords missed comes in by meaning', async () => {
        assert.equal(findMemory(root, query).cards.length, 0, 'keywords alone find nothing');
        const hybrid = await findMemoryHybrid(root, query, { env: env({ PLUTOS_EMBED_MODEL: 'fake-embed' }) });
        assert.match(hybrid.engine, /\+ollama$/);
        assert.ok(hybrid.cards[0]?.text.includes('Paddle'), JSON.stringify(hybrid.cards));
        assert.ok(hybrid.cards[0].why.some(w => w.startsWith('meaning ')));
        assert.ok(!hybrid.cards.some(c => c.text.includes('staging')), 'an unrelated record stays out');
        assert.ok(fs.existsSync(embedCachePath(root)), 'the vectors are cached');
    });

    await check('cached vectors are reused: a second find embeds only the query', async () => {
        const before = calls;
        await findMemoryHybrid(root, query, { env: env({ PLUTOS_EMBED_MODEL: 'fake-embed' }) });
        assert.equal(calls - before, 1);
    });

    await check('the config file names the model; PLUTOS_EMBED_MODEL=off wins over it', async () => {
        setEmbedConfig(root, { model: 'fake-embed', minSimilarity: 0.7 });
        assert.deepEqual(JSON.parse(fs.readFileSync(embedConfigPath(root), 'utf8')), { model: 'fake-embed', minSimilarity: 0.7 });
        assert.equal(embedConfig(root, {}).on, true);
        assert.equal(embedConfig(root, { PLUTOS_EMBED_MODEL: 'off' }).on, false);
        setEmbedConfig(root, { model: 'off' });
        assert.equal(fs.existsSync(embedConfigPath(root)), false);
        assert.throws(() => setEmbedConfig(root, { model: 'x', minSimilarity: 3 }), /between 0 and 1/);
    });

    await check('fusion keeps every keyword hit and admits meaning-only records above the threshold', async () => {
        const fused = fuseRankings(['a', 'b'], [{ id: 'c', sim: 0.9 }, { id: 'b', sim: 0.8 }, { id: 'd', sim: 0.3 }], { minSimilarity: 0.6 });
        assert.deepEqual(fused.map(f => f.id).sort(), ['a', 'b', 'c']);
        assert.equal(fused[0].id, 'b', 'a record both rankings agree on leads');
        // 40 records: the standout rule. One far above the rest comes in; the crowd does not.
        const crowd = Array.from({ length: 39 }, (_, i) => ({ id: `r${i}`, sim: 0.40 + (i % 5) * 0.01 }));
        const many = fuseRankings([], [{ id: 'hit', sim: 0.62 }, ...crowd]);
        assert.deepEqual(many.map(f => f.id), ['hit']);
        assert.equal(fuseRankings([], crowd).length, 0, 'nothing stands out in a flat crowd');
        assert.ok(standoutBar([{ id: 'hit', sim: 0.62 }, ...crowd]) < 0.62);
        assert.match(queryText('soru', 'qwen3-embedding:0.6b'), /^Instruct: .*\nQuery: soru$/);
        assert.equal(queryText('soru', 'bge-m3'), 'soru');
        assert.equal(recordText({ title: 'T', text: 'x' }, 'embeddinggemma'), 'title: none | text: T. x');
        assert.equal(Math.round(cosine([1, 0], [1, 0]) * 100), 100);
        assert.equal(cosine([1, 0], [0, 1]), 0);
    });

    await check('OpenCode: the entry is its local shape in .opencode/opencode.json, beside the owner settings', async () => {
        const client = findClient('opencode');
        assert.ok(client && findClient('open-code') === client);
        const entry = configEntry(client, root);
        assert.equal(entry.type, 'local');
        assert.deepEqual(entry.command, ['node', path.join(root, '.plutos', 'plutos-launch.mjs')]);
        assert.equal(entry.environment.PLUTOS_PROJECT_ROOT, root);
        assert.deepEqual(Object.keys(JSON.parse(snippet(client, root))), ['mcp']);
        fs.mkdirSync(path.join(root, '.opencode'), { recursive: true });
        fs.writeFileSync(path.join(root, '.opencode', 'opencode.json'), JSON.stringify({ model: 'x/y', mcp: { other: { type: 'local', command: ['a'] } } }));
        const wrote = wireClient('opencode', root);
        assert.equal(wrote.written, true);
        const config = JSON.parse(fs.readFileSync(path.join(root, '.opencode', 'opencode.json'), 'utf8'));
        assert.equal(config.model, 'x/y', 'the owner\'s settings stay');
        assert.ok(config.mcp.other && config.mcp.plutos, 'other servers stay');
        assert.equal(isWired(client, root), true);
        assert.match(wrote.privacyNotice || '', /uses x\/y.*training/s, 'a hosted model gets the privacy notice');
        const local = JSON.parse(fs.readFileSync(path.join(root, '.opencode', 'opencode.json'), 'utf8'));
        fs.writeFileSync(path.join(root, '.opencode', 'opencode.json'), JSON.stringify({ ...local, model: 'ollama/qwen3' }));
        assert.equal(opencodePrivacyNotice(root), null, 'a local model gets none');
    });

    await check('OpenCode: a JSONC twin is never edited; the snippet is offered instead', async () => {
        fs.writeFileSync(path.join(root, '.opencode', 'opencode.jsonc'), '// mine\n{}\n');
        assert.throws(() => wireClient('opencode', root), /opencode\.jsonc exists/);
    });

    console.log(`memory-embed-test: ${passed} passed`);
} finally {
    server.close();
    fs.rmSync(tmp, { recursive: true, force: true });
}
