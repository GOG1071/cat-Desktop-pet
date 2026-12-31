// Dumps the original assets of the JS overlay into rust/cat-engine/assets (original-first, contract C3).
//   bun dump-assets.mjs            write the dumps
//   bun dump-assets.mjs --check    regenerate in memory and compare with the files on disk (exit 1 on drift)
// Every JSON dump carries a "sha256" of its own bytes (computed with that field set to 64 zeros);
// rust/cat-engine/tests/contract_test.rs recomputes it, so a hand edit turns the test red.
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import crypto from 'node:crypto';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const repo = path.resolve(here, '../..');
const out = path.join(repo, 'rust/cat-engine/assets');
const ZERO = '0'.repeat(64);
const sha = (b) => crypto.createHash('sha256').update(b).digest('hex');

// The first JSON key is the self hash; everything else follows in a fixed order.
function selfHashed(obj) {
  const text = JSON.stringify({ sha256: ZERO, ...obj }, null, 1) + '\n';
  return text.replace(ZERO, sha(text));
}

export function buildAssets() {
  const require = createRequire(import.meta.url);
  const rig = require(path.join(repo, 'www/engine/rig.js'));
  const coats = rig.COATS;
  const roundTrip = JSON.parse(JSON.stringify(coats));
  if (JSON.stringify(roundTrip) !== JSON.stringify(coats)) throw new Error('COATS does not survive a JSON round trip (functions or NaN inside)');
  const files = new Map(); // relative path -> Buffer | string

  files.set('coats.json', selfHashed({
    source: 'www/engine/rig.js COATS (lines 36-284)',
    count: Object.keys(coats).length,
    coats,
  }));

  // sounds.js declares `const CatSounds`; evaluate it in a bare context and read the binding.
  const ctx = vm.createContext({});
  const src = fs.readFileSync(path.join(repo, 'www/engine/sounds.js'), 'utf8');
  const sounds = vm.runInContext(src + '\nCatSounds', ctx);
  const entries = {};
  for (const name of Object.keys(sounds)) {
    if (typeof sounds[name] !== 'string') continue;
    const bytes = Buffer.from(sounds[name], 'base64');
    files.set(`sounds/${name}.mp3`, bytes);
    entries[name] = { sha256: sha(bytes), bytes: bytes.length };
  }
  files.set('sounds/loops.json', selfHashed({
    source: 'www/engine/sounds.js (loops: [start, length] in seconds)',
    loops: JSON.parse(JSON.stringify(sounds.loops)),
    files: entries,
  }));
  return files;
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const files = buildAssets();
  const check = process.argv.includes('--check');
  let drift = 0;
  for (const [rel, data] of files) {
    const p = path.join(out, rel);
    if (check) {
      const have = fs.existsSync(p) ? fs.readFileSync(p) : null;
      if (!have || !have.equals(Buffer.from(data))) { console.error(`DRIFT ${rel}: www/ no longer matches the dump; run: bun tools/golden/dump-assets.mjs`); drift++; }
    } else {
      fs.mkdirSync(path.dirname(p), { recursive: true });
      fs.writeFileSync(p, data);
    }
  }
  if (check) {
    if (drift) process.exit(1);
    console.log(`dump-assets --check: ${files.size} files match www/`);
  } else {
    console.log(`dump-assets: wrote ${files.size} files to ${path.relative(repo, out)}`);
  }
}
