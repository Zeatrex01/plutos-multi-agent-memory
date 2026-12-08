// Optional semantic ranking for `memory find`, through a local Ollama embedding model. Off unless
// the owner names a model; keyword search (lib/memory.mjs findMemory) stays the base and answers
// exactly as before when this is off, when Ollama is not running, or when a call fails or is slow.
//
// Configuration, per machine (the model lives on this machine, not in the repository):
//   - `.plutos/embed.json` { model, url?, standout?, minSimilarity? }, written by `plutos memory embed --model <name>`;
//   - or the environment: PLUTOS_EMBED_MODEL, PLUTOS_OLLAMA_URL, PLUTOS_EMBED_STANDOUT, PLUTOS_EMBED_MIN_SIMILARITY,
//     which win over the file. PLUTOS_EMBED_MODEL=off turns it off whatever the file says.
// The vectors are cached in `.plutos/embed-cache.json`, keyed by a hash of model + text, so a
// record is embedded once; the files stay the truth and the cache is rebuilt on demand.
//
// Nothing here is a dependency: Node's own fetch talks to Ollama's HTTP API on localhost. No model
// is downloaded by PLUT_OS; the owner pulls one with `ollama pull <name>`.
import fs from 'fs';
import path from 'path';
import { createHash } from 'crypto';

export const EMBED_DEFAULTS = {
    url: 'http://127.0.0.1:11434',
    // A record comes in on meaning alone (no keyword match) when its similarity stands out from the
    // other records for the same query: at least `standout` standard deviations above their mean.
    // A fixed cosine threshold does not carry between models: on qwen3-embedding:0.6b (owner's
    // machine, 298 records, 2026-12-08) relevant records scored 0.55 to 0.70 and unrelated ones up to
    // 0.63. minSimilarity is an optional absolute floor on top, off (0) unless the owner sets it.
    // Measured the same day over ten queries: no value separates cleanly (3.5: 2 relevant, 1 unrelated
    // admitted; 3: 6 and 6; 2.5: 11 and 16), so the default is the strict one: few additions, mostly right.
    standout: 3.5,
    smallProject: 30,           // fewer records than this: the fixed cosine below, not the standout rule
    smallProjectSimilarity: 0.6,
    minSimilarity: 0,
    queryTimeoutMs: 2500,   // one query embedding; past it the keyword answer stands
    probeTimeoutMs: 90000,  // `memory embed`'s first call, which may load the model
    batchTimeoutMs: 30000,  // one batch of record embeddings
    batchSize: 32,
    fillBudgetMs: 8000,     // at most this long filling the cache inside one find; the rest waits for the next
    rrfK: 60                // reciprocal rank fusion constant
};

export function embedConfigPath(projectRoot) { return path.join(projectRoot, '.plutos', 'embed.json'); }
export function embedCachePath(projectRoot) { return path.join(projectRoot, '.plutos', 'embed-cache.json'); }

function readJson(file) {
    try { return JSON.parse(fs.readFileSync(file, 'utf8')); } catch { return null; }
}
function writeJson(file, value) {
    fs.mkdirSync(path.dirname(file), { recursive: true });
    const tmp = `${file}.${process.pid}.tmp`;
    fs.writeFileSync(tmp, JSON.stringify(value) + '\n', 'utf8');
    fs.renameSync(tmp, file);
}

/** → { on, model, url, minSimilarity, source } — on is false when no model is named. */
export function embedConfig(projectRoot, env = process.env) {
    const file = readJson(embedConfigPath(projectRoot)) || {};
    const envModel = String(env.PLUTOS_EMBED_MODEL || '').trim();
    if (envModel.toLowerCase() === 'off') return { on: false, model: '', url: '', standout: EMBED_DEFAULTS.standout, minSimilarity: EMBED_DEFAULTS.minSimilarity, source: 'env (off)' };
    const model = envModel || String(file.model || '').trim();
    const url = String(env.PLUTOS_OLLAMA_URL || file.url || EMBED_DEFAULTS.url).replace(/\/+$/, '');
    const raw = Number(env.PLUTOS_EMBED_MIN_SIMILARITY || file.minSimilarity);
    const minSimilarity = Number.isFinite(raw) && raw > 0 && raw < 1 ? raw : EMBED_DEFAULTS.minSimilarity;
    const z = Number(env.PLUTOS_EMBED_STANDOUT || file.standout);
    const standout = Number.isFinite(z) && z > 0 && z <= 10 ? z : EMBED_DEFAULTS.standout;
    return { on: !!model, model, url, standout, minSimilarity, source: envModel ? 'env' : model ? '.plutos/embed.json' : 'none' };
}

/** Write or clear this machine's choice. model '' (or 'off') removes the file. */
export function setEmbedConfig(projectRoot, { model, url, minSimilarity, standout } = {}) {
    const file = embedConfigPath(projectRoot);
    const name = String(model || '').trim();
    if (!name || name.toLowerCase() === 'off') {
        if (fs.existsSync(file)) fs.unlinkSync(file);
        return { on: false };
    }
    const value = { model: name };
    if (url) value.url = String(url).replace(/\/+$/, '');
    if (minSimilarity !== undefined && minSimilarity !== '') {
        const n = Number(minSimilarity);
        if (!(n > 0 && n < 1)) throw new Error('--min-similarity is a number between 0 and 1.');
        value.minSimilarity = n;
    }
    if (standout !== undefined && standout !== '') {
        const z = Number(standout);
        if (!(z > 0 && z <= 10)) throw new Error('--standout is a number above 0, at most 10.');
        value.standout = z;
    }
    writeJson(file, value);
    return { on: true, ...value };
}

async function post(url, body, timeoutMs) {
    const res = await fetch(url, {
        method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body),
        signal: AbortSignal.timeout(timeoutMs)
    });
    if (!res.ok) {
        const text = await res.text().catch(() => '');
        const err = new Error(`Ollama answered ${res.status}${text ? `: ${text.slice(0, 160)}` : ''}`);
        err.status = res.status;
        throw err;
    }
    return res.json();
}

/** Embed a list of texts with Ollama. /api/embed (batch) first; /api/embeddings (one at a time) for
 *  an older Ollama that lacks it. → number[][] in the same order, or throws. */
export async function ollamaEmbed(config, texts, { timeoutMs = EMBED_DEFAULTS.batchTimeoutMs } = {}) {
    if (!texts.length) return [];
    try {
        const out = await post(`${config.url}/api/embed`, { model: config.model, input: texts }, timeoutMs);
        if (!Array.isArray(out?.embeddings) || out.embeddings.length !== texts.length) throw new Error('Ollama returned no embeddings');
        return out.embeddings;
    } catch (e) {
        if (e.status !== 404 || /model/i.test(e.message)) throw e;
        const vectors = [];
        for (const prompt of texts) {
            const one = await post(`${config.url}/api/embeddings`, { model: config.model, prompt }, timeoutMs);
            if (!Array.isArray(one?.embedding)) throw new Error('Ollama returned no embedding');
            vectors.push(one.embedding);
        }
        return vectors;
    }
}

// What each model family expects around the text. An embedding model trained with task prompts
// ranks noticeably worse on bare text (qwen3-embedding, one Turkish query on the owner's machine:
// top similarity 0.35 bare, 0.55 with its instruction). A family not listed gets the bare text.
const TASK = 'Given a question about a software project, retrieve the recorded decisions, facts and session notes that answer it';
const PROMPTS = [
    { match: /qwen3-embedding/i, query: (t) => `Instruct: ${TASK}\nQuery: ${t}`, doc: (t) => t },
    { match: /embeddinggemma/i, query: (t) => `task: search result | query: ${t}`, doc: (t) => `title: none | text: ${t}` },
    { match: /nomic-embed/i, query: (t) => `search_query: ${t}`, doc: (t) => `search_document: ${t}` },
    { match: /(^|[/:-])e5[-:]|multilingual-e5/i, query: (t) => `query: ${t}`, doc: (t) => `passage: ${t}` },
    { match: /bge-(small|base|large)-en|mxbai-embed/i, query: (t) => `Represent this sentence for searching relevant passages: ${t}`, doc: (t) => t }
];
const BARE = { query: (t) => t, doc: (t) => t };
export function promptsFor(model) { return PROMPTS.find(p => p.match.test(String(model))) || BARE; }

export function cosine(a, b) {
    if (!a || !b || a.length !== b.length) return 0;
    let dot = 0, na = 0, nb = 0;
    for (let i = 0; i < a.length; i++) { dot += a[i] * b[i]; na += a[i] * a[i]; nb += b[i] * b[i]; }
    return na && nb ? dot / Math.sqrt(na * nb) : 0;
}

const keyOf = (model, text) => createHash('sha256').update(`${model}\n${text}`).digest('hex').slice(0, 32);
const plainText = (record) => [record.title, record.text].filter(Boolean).join('. ').slice(0, 2000);
/** The text embedded for a record: its title and text, in the form the model expects for a document. */
export const recordText = (record, model = '') => promptsFor(model).doc(plainText(record));
/** The text embedded for a query, in the form the model expects. */
export const queryText = (query, model = '') => promptsFor(model).query(String(query).slice(0, 2000));

/** Vectors for the records, from the cache, embedding the missing ones within the fill budget.
 *  → { vectors: Map<id, number[]>, embedded, missing } — never throws on a cache problem. */
export async function recordVectors(projectRoot, config, records, { fillBudgetMs = EMBED_DEFAULTS.fillBudgetMs, now = Date.now } = {}) {
    const file = embedCachePath(projectRoot);
    const cached = readJson(file);
    const old = cached && cached.model === config.model && cached.vectors && typeof cached.vectors === 'object' ? cached.vectors : {};
    const keep = {};
    const vectors = new Map();
    const todo = [];
    for (const record of records) {
        const key = keyOf(config.model, recordText(record, config.model));
        if (Array.isArray(old[key])) { keep[key] = old[key]; vectors.set(record.id, old[key]); }
        else todo.push({ record, key });
    }
    const started = now();
    let embedded = 0;
    for (let i = 0; i < todo.length && now() - started < fillBudgetMs; i += EMBED_DEFAULTS.batchSize) {
        const batch = todo.slice(i, i + EMBED_DEFAULTS.batchSize);
        const left = Math.max(1000, fillBudgetMs - (now() - started));
        const got = await ollamaEmbed(config, batch.map(b => recordText(b.record, config.model)), { timeoutMs: Math.min(EMBED_DEFAULTS.batchTimeoutMs, left) });
        batch.forEach((b, n) => { keep[b.key] = got[n]; vectors.set(b.record.id, got[n]); });
        embedded += batch.length;
    }
    // Only the current records are kept: a removed or reworded record drops out of the cache.
    if (embedded || Object.keys(keep).length !== Object.keys(old).length) {
        try { writeJson(file, { model: config.model, vectors: keep }); } catch { /* a cache that cannot be written is rebuilt next time */ }
    }
    return { vectors, embedded, missing: todo.length - embedded };
}

/** Mean and standard deviation of the similarities for one query. */
export function similarityStats(semantic) {
    const n = semantic.length;
    if (!n) return { mean: 0, std: 0, n: 0 };
    const mean = semantic.reduce((sum, r) => sum + r.sim, 0) / n;
    const std = Math.sqrt(semantic.reduce((sum, r) => sum + (r.sim - mean) ** 2, 0) / n);
    return { mean, std, n };
}

/** The similarity a semantic-only record must reach for this query. Among n records the largest
 *  possible distance from the mean is √(n−1) deviations, so a small project cannot use the standout
 *  rule: under `smallProject` records it is a fixed cosine instead (minSimilarity, or 0.6). */
export function standoutBar(semantic, { standout = EMBED_DEFAULTS.standout, minSimilarity = EMBED_DEFAULTS.minSimilarity } = {}) {
    const { mean, std, n } = similarityStats(semantic);
    if (n < EMBED_DEFAULTS.smallProject) return minSimilarity || EMBED_DEFAULTS.smallProjectSimilarity;
    // With every similarity equal nothing stands out; std 0 would admit all.
    return std > 1e-9 ? Math.max(minSimilarity, mean + standout * std) : Infinity;
}

/** Fuse a keyword ranking and a semantic ranking (reciprocal rank fusion).
 *  keyword: ids in keyword order (each already passed the floor); semantic: [{ id, sim }] sorted by sim.
 *  A keyword hit always stays. A semantic-only record needs to stand out for this query:
 *  sim ≥ mean + standout × std over all the records, and sim ≥ minSimilarity when that is set.
 *  → [{ id, score, sim, keywordRank, semanticRank }] best first. */
export function fuseRankings(keyword, semantic, { standout = EMBED_DEFAULTS.standout, minSimilarity = EMBED_DEFAULTS.minSimilarity, k = EMBED_DEFAULTS.rrfK } = {}) {
    const bar = standoutBar(semantic, { standout, minSimilarity });
    const rows = new Map();
    keyword.forEach((id, i) => rows.set(id, { id, score: 1 / (k + i + 1), sim: null, keywordRank: i + 1, semanticRank: null }));
    semantic.forEach(({ id, sim }, i) => {
        const row = rows.get(id);
        if (row) { row.score += 1 / (k + i + 1); row.sim = sim; row.semanticRank = i + 1; }
        else if (sim >= bar) rows.set(id, { id, score: 1 / (k + i + 1), sim, keywordRank: null, semanticRank: i + 1 });
    });
    return [...rows.values()].sort((a, b) => b.score - a.score || (b.sim ?? 0) - (a.sim ?? 0) || a.id.localeCompare(b.id));
}

/** Is Ollama reachable with this model? → { ok, dims?, error? } (for `plutos memory embed`). */
export async function probeEmbed(config) {
    try {
        // A cold model loads first (bge-m3 took 14.6 s on the owner's machine), so the probe waits longer
        // than a find does; the load also warms the model for the embedding that follows.
        const [v] = await ollamaEmbed(config, ['ping'], { timeoutMs: EMBED_DEFAULTS.probeTimeoutMs });
        return { ok: true, dims: v.length };
    } catch (e) {
        return { ok: false, error: e.name === 'TimeoutError' ? 'Ollama did not answer in time' : /fetch failed|ECONNREFUSED/i.test(String(e.message) + String(e.cause?.code || '')) ? `Ollama is not running at ${config.url}` : e.message };
    }
}
