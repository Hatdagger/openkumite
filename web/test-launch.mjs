// Run after sh web/build.sh --fast. Exercise the real worker Wasm with read-only in-memory OPFS files.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { initSync, state } from './pkg/kumite_convert_web.js';

const read = (path) => readFileSync(new URL(path, import.meta.url));
const cases = JSON.parse(read('../crates/kumite_catalog/tests/launch_cases.json'));
const firstStore = { t3: 0, t2: 2, cs: 4, t3arcade: 9, ttt: 11, t4: 13, vf4: 15, br1: 17, br2: 19, br3: 21, doa2: 23, tobal2: 25, sc2: 27 };
const stores = new Map();
Object.assign(globalThis, {
  okc_store_size(id) { return stores.get(id)?.length ?? 0; },
  okc_store_read(id, offset, buffer) {
    if (buffer.length) buffer.set(stores.get(id).subarray(offset, offset + buffer.length));
  },
  okc_store_truncate() {}, // state() uses read-only snapshots, as in convert_worker.js
  okc_panic(message) { throw new Error(message); },
});
initSync({ module: read('./pkg/kumite_convert_web_bg.wasm') });

for (const test of cases) {
  stores.clear();
  for (const [part, entries] of Object.entries(test.packs)) {
    const id = firstStore[part];
    assert.ok(Number.isInteger(id), part);
    const files = {};
    const data = [];
    let offset = 0;
    for (const [path, value] of Object.entries(entries)) {
      const bytes = Buffer.from(JSON.stringify(value));
      files[path] = [offset, bytes.length];
      data.push(bytes);
      offset += bytes.length;
    }
    stores.set(id, Buffer.concat(data));
    stores.set(id + 1, Buffer.from(JSON.stringify({ version: 1, files, done: [] })));
  }
  const result = JSON.parse(state());
  assert.equal(result.playable[test.game], !!test.play, test.name);
  if (test.repair) assert.ok(result.incomplete.includes(test.repair), test.name);
  if (test.install) assert.equal(result[test.install], null, test.name);
}
console.log(`Passed ${cases.length} browser launch cases`);
