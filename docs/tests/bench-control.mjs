// Kontrol akisi dilimi: uretilen JS vs elle yazilmis JS.
//
// Sorular:
//   - Guard + kanitli indeks gercekten ucuz mu?
//   - while/continue/break dallanmasi JIT dostu mu?
//   - $comet_div / $comet_rem helper cagrisi ne kadar maliyetli?
//   - ! / || / && codegen'i elle yazilmis karsiligiyla paritede mi?
//
// Metodoloji bench-array.mjs ile ayni: her (vaka, varyant) cifti AYRI Node
// surecinde olculur, isinma sonrasi turlarin en iyisi alinir, REPEAT ayri
// surecte tekrarlanip surec sonuclarinin medyani raporlanir. Birim: ns / cagri.
//
// Ortam degiskenleri:
//   CONTROL_N       cagri sayisi (varsayilan 5M)
//   CONTROL_ROUNDS  isinma sonrasi tur sayisi (varsayilan 7)
//   CONTROL_REPEAT  surec tekrari (varsayilan 3)
//   CONTROL_WARM    isinma cagrisi (varsayilan 300k)
//   CONTROL_ECHO=1  cocuk surec ciktisini aynen yaz (trace icin)
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import * as gen from "../../dev/out/generated.mjs";

const N = Number(process.env.CONTROL_N ?? 5_000_000);
const ROUNDS = Number(process.env.CONTROL_ROUNDS ?? 7);
const REPEAT = Number(process.env.CONTROL_REPEAT ?? 3);
const WARM = Number(process.env.CONTROL_WARM ?? 300_000);

const makeU8 = (n) => {
  const a = new Uint8Array(n);
  for (let i = 0; i < n; i++) a[i] = (i * 31 + 7) & 255;
  return a;
};

// Harness donguleri. Her cocuk surec tek bir fonksiyon varyantini olcer.
const readIn = (fn, n, a) => {
  let s = 0;
  for (let i = 0; i < n; i++) s = (s + fn(a, Math.imul(i, 131) & 255)) | 0;
  return s;
};
const readOut = (fn, n, a) => {
  let s = 0;
  for (let i = 0; i < n; i++) s = (s + fn(a, i & 511)) | 0;
  return s;
};
const skip = (fn, n) => {
  let s = 0;
  for (let i = 0; i < n; i++) s = (s + fn(i & 15)) | 0;
  return s;
};
const div = (fn, n) => {
  let s = 0;
  for (let i = 0; i < n; i++) {
    const a = Math.imul(i, 2654435761);
    const b = (i & 15) + 1;
    s = (s + fn(a, b)) | 0;
  }
  return s;
};
const between = (fn, n) => {
  let s = 0;
  for (let i = 0; i < n; i++) {
    if (fn((i * 37) & 255, 10, 100)) s++;
  }
  return s;
};

const readGuards = (a, i) => {
  if (!(a instanceof Uint8Array)) throw new TypeError("a: Uint8Array bekleniyor");
  if ((i >>> 0) !== i) throw new TypeError("i: u32 bekleniyor");
  if (i < a.length && i >= 0) return a[i];
  return 0;
};
const readNaive = (a, i) => a[i];

const skipGuards = (n) => {
  if ((n >>> 0) !== n) throw new TypeError("n: u32 bekleniyor");
  let i = 0;
  let s = 0;
  while (i < n) {
    i = i + 1;
    if (i === 5) continue;
    if (i > 10) break;
    s = (s + i) >>> 0;
  }
  return s;
};
const skipNaive = (n) => {
  let i = 0;
  let s = 0;
  while (i < n) {
    i = i + 1;
    if (i === 5) continue;
    if (i > 10) break;
    s = (s + i) >>> 0;
  }
  return s;
};

const cometDiv = (a, b) => {
  if (b === 0) throw new RangeError("bolme sifir");
  return (a / b) | 0;
};
const cometRem = (a, b) => {
  if (b === 0) throw new RangeError("mod sifir");
  return (a % b) | 0;
};
const divGuards = (a, b) => {
  if ((a | 0) !== a) throw new TypeError("a: i32 bekleniyor");
  if ((b | 0) !== b) throw new TypeError("b: i32 bekleniyor");
  if (b === 0) throw new RangeError("bolme sifir");
  const d = (a / b) | 0;
  if (b === 0) throw new RangeError("mod sifir");
  const r = (a % b) | 0;
  return (d + r) | 0;
};
const divHelper = (a, b) => {
  if ((a | 0) !== a) throw new TypeError("a: i32 bekleniyor");
  if ((b | 0) !== b) throw new TypeError("b: i32 bekleniyor");
  return ((cometDiv(a, b) | 0) + (cometRem(a, b) | 0)) | 0;
};
const divNaive = (a, b) => (((a / b) | 0) + ((a % b) | 0)) | 0;

const betweenGuards = (x, lo, hi) => {
  if ((x >>> 0) !== x) throw new TypeError("x: u32 bekleniyor");
  if ((lo >>> 0) !== lo) throw new TypeError("lo: u32 bekleniyor");
  if ((hi >>> 0) !== hi) throw new TypeError("hi: u32 bekleniyor");
  return !((x < lo) || (x > hi));
};
const betweenNaive = (x, lo, hi) => !((x < lo) || (x > hi));
const betweenDirect = (x, lo, hi) => x >= lo && x <= hi;

const cases = [
  {
    name: "readU8 in-bounds",
    setup: () => makeU8(256),
    run: readIn,
    variants: [
      ["generated", gen.readU8],
      ["hand+guards", readGuards],
      ["hand naive", readNaive],
    ],
  },
  {
    name: "readU8 out-of-bounds",
    setup: () => makeU8(256),
    run: readOut,
    variants: [
      ["generated", gen.readU8],
      ["hand+guards", readGuards],
    ],
  },
  {
    name: "skipFive",
    setup: () => undefined,
    run: skip,
    variants: [
      ["generated", gen.skipFive],
      ["hand+guards", skipGuards],
      ["hand naive", skipNaive],
    ],
  },
  {
    name: "divRem",
    setup: () => undefined,
    run: div,
    variants: [
      ["generated", gen.divRem],
      ["hand helper", divHelper],
      ["hand+guards", divGuards],
      ["hand naive", divNaive],
    ],
  },
  {
    name: "between",
    setup: () => undefined,
    run: between,
    variants: [
      ["generated", gen.between],
      ["hand+guards", betweenGuards],
      ["hand direct", betweenDirect],
      ["hand naive", betweenNaive],
    ],
  },
];

function child(caseName, variantLabel) {
  const c = cases.find((x) => x.name === caseName);
  const fn = c.variants.find(([label]) => label === variantLabel)[1];
  const data = c.setup();

  for (let r = 0; r < 3; r++) c.run(fn, WARM, data);
  let best = Infinity;
  let checksum = 0;
  for (let r = 0; r < ROUNDS; r++) {
    const t0 = performance.now();
    checksum = c.run(fn, N, data);
    const ms = performance.now() - t0;
    if (ms < best) best = ms;
  }
  console.log("RESULT " + JSON.stringify({ ns: (best * 1e6) / N, checksum }));
}

function shuffled(list, seed) {
  const a = [...list];
  let s = seed >>> 0;
  for (let i = a.length - 1; i > 0; i--) {
    s = (Math.imul(s, 1664525) + 1013904223) >>> 0;
    const j = s % (i + 1);
    [a[i], a[j]] = [a[j], a[i]];
  }
  return a;
}

function median(xs) {
  const a = [...xs].sort((x, y) => x - y);
  const m = a.length >> 1;
  return a.length % 2 ? a[m] : (a[m - 1] + a[m]) / 2;
}

function parent() {
  const self = fileURLToPath(import.meta.url);
  const echo = process.env.CONTROL_ECHO === "1";
  console.log(
    `N=${N} ROUNDS=${ROUNDS} REPEAT=${REPEAT} (ns / cagri, medyan, her vaka ayri surecte)`
  );

  const rows = cases.flatMap((c) =>
    c.variants.map(([label]) => ({ caseName: c.name, label }))
  );
  const samples = new Map();
  const checksums = new Map();
  let failed = false;

  for (let rep = 0; rep < REPEAT; rep++) {
    for (const row of shuffled(rows, rep + 1)) {
      const p = spawnSync(process.execPath, [...process.execArgv, self], {
        env: {
          ...process.env,
          CONTROL_CASE: row.caseName,
          CONTROL_VARIANT: row.label,
        },
        encoding: "utf8",
        maxBuffer: 512 * 1024 * 1024,
      });
      const out = (p.stdout ?? "") + (p.stderr ?? "");
      if (echo) {
        process.stdout.write(`--- ${row.caseName} / ${row.label} (rep ${rep}) ---\n${out}\n`);
      }
      const line = out.split("\n").find((l) => l.startsWith("RESULT "));
      if (!line) {
        console.log(
          `${row.caseName} / ${row.label} HATA: sonuc yok (exit ${p.status})`
        );
        failed = true;
        continue;
      }
      const r = JSON.parse(line.slice(7));
      const key = `${row.caseName}\u0000${row.label}`;
      if (!samples.has(key)) samples.set(key, []);
      samples.get(key).push(r.ns);
      checksums.set(key, r.checksum);
    }
  }

  for (const c of cases) {
    console.log(`\n== ${c.name} ==`);
    console.log("varyant         min ns   medyan ns   medyan/naive   checksum");
    const medians = new Map();
    for (const [label] of c.variants) {
      const key = `${c.name}\u0000${label}`;
      const xs = samples.get(key) ?? [];
      if (xs.length === 0) continue;
      medians.set(label, median(xs));
    }
    const naive = medians.get("hand naive");
    for (const [label] of c.variants) {
      const key = `${c.name}\u0000${label}`;
      const xs = samples.get(key) ?? [];
      if (xs.length === 0) continue;
      const min = Math.min(...xs);
      const med = median(xs);
      const ratio = naive ? `x${(med / naive).toFixed(2)}` : "-";
      console.log(
        `${label.padEnd(15)} ${min.toFixed(3).padStart(7)} ${med
          .toFixed(3)
          .padStart(10)}   ${ratio.padStart(7)}        ${checksums.get(key)}`
      );
    }
    const values = c.variants
      .map(([label]) => checksums.get(`${c.name}\u0000${label}`))
      .filter((x) => x !== undefined);
    console.log(new Set(values).size === 1 ? "checksum: ayni" : "checksum: FARKLI (!)");
  }

  if (failed) process.exitCode = 1;
}

if (process.env.CONTROL_CASE) {
  child(process.env.CONTROL_CASE, process.env.CONTROL_VARIANT);
} else {
  parent();
}
