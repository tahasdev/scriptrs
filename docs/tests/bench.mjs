// Uretilen JS vs elle yazilmis JS.
// Her (case, varyant) cifti AYRI Node isleminde olculur: feedback/inlining paylasilmaz.
//   generated   : derleyicinin uretdigi kod (guard'lar dahil)
//   hand+guards : ayni semantigi elle yazilmis hali
//   hand naive  : guard'siz duz JS (sinir maliyetinin ust siniri)
//
// loopSum kasalari: disaridan tek cagri = tek sinir gecisi, icinde `inner` iterasyon.
// Sure, ic iterasyon basina ns olarak raporlanir; `inner` buyudukce sinir maliyeti
// yayilmali.
//
// Ortam degiskenleri: BENCH_N, BENCH_ROUNDS, BENCH_ECHO=1 (cocuk ciktisini aynen yaz: trace icin)
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import * as gen from "../../dev/out/generated.mjs";

const N = Number(process.env.BENCH_N ?? 50_000_000); // toplam ic iterasyon
const ROUNDS = Number(process.env.BENCH_ROUNDS ?? 7);
const REPEAT = Number(process.env.BENCH_REPEAT ?? 3); // her varyant kac ayri surecte olculur (en iyisi alinir)
const WARM = 300_000;

// f: olculen fonksiyon, n: dis dongu sayisi, k: ic iterasyon sayisi (degisken, sabit degil)
const mkLoop = (body) =>
  new Function("f", "n", "k", `let s = 0; for (let i = 0; i < n; i++) { ${body} } return s;`);

const stepH = (acc, i) => ((acc ^ i) + i) | 0;
const loopGuards = (n) => {
  if ((n | 0) !== n) throw new TypeError("n: i32 bekleniyor");
  let acc = 0;
  for (let i = 0; i < n; i++) acc = stepH(acc, i);
  return acc;
};
const loopNaive = (n) => {
  let acc = 0;
  for (let i = 0; i < n; i++) acc = stepH(acc, i);
  return acc;
};
// Uretilen dongu bicimi: bitis degeri ayri bir degiskende (i$e).
const loopGuardsE = (n) => {
  if ((n | 0) !== n) throw new TypeError("n: i32 bekleniyor");
  let acc = 0;
  for (let i = 0, e = n; i < e; i++) acc = stepH(acc, i);
  return acc;
};

const loopCase = (inner) => ({
  name: `loopSum k=${inner}`,
  inner,
  body: "s = (s + f(k)) | 0;",
  variants: [
    ["generated", gen.loopSum],
    ["hand+guards", loopGuards],
    ["hand+guards $e", loopGuardsE],
    ["hand naive", loopNaive],
  ],
});

const cases = [
  {
    name: "addU8",
    inner: 1,
    body: "s = (s + f(i & 255, (i >> 3) & 255)) | 0;",
    variants: [
      ["generated", gen.addU8],
      [
        "hand+guards",
        (a, b) => {
          if ((a & 255) !== a) throw new TypeError("a: u8 bekleniyor");
          if ((b & 255) !== b) throw new TypeError("b: u8 bekleniyor");
          return (a + b) & 255;
        },
      ],
      ["hand naive", (a, b) => (a + b) & 255],
    ],
  },
  {
    name: "dbl",
    inner: 1,
    body: "s = (s + f(i % 101)) | 0;",
    variants: [
      ["generated", gen.dbl],
      [
        "hand+guards",
        (x) => {
          if ((x | 0) !== x || x < 0 || x > 100) throw new RangeError("x");
          return x + x;
        },
      ],
      ["hand naive", (x) => x + x],
    ],
  },
  {
    name: "mulWrap",
    inner: 1,
    body: "s = (s + f(i, (i * 3) | 0)) | 0;",
    variants: [
      ["generated", gen.mulWrap],
      [
        "hand+guards",
        (a, b) => {
          a = a | 0;
          b = b | 0;
          return Math.imul(a, b);
        },
      ],
      ["hand naive", (a, b) => Math.imul(a, b)],
    ],
  },
  loopCase(1),
  loopCase(10),
  loopCase(100),
  loopCase(1000),
];

function child(caseName, variantLabel) {
  const c = cases.find((x) => x.name === caseName);
  const fn = c.variants.find(([l]) => l === variantLabel)[1];
  const inner = c.inner;
  const outer = Math.floor(N / inner);
  const loop = mkLoop(c.body);
  const warmOuter = Math.max(2000, Math.floor(WARM / inner));
  for (let r = 0; r < 5; r++) loop(fn, warmOuter, inner);
  let best = Infinity;
  let checksum = 0;
  for (let r = 0; r < ROUNDS; r++) {
    const t0 = performance.now();
    checksum = loop(fn, outer, inner);
    const ms = performance.now() - t0;
    if (ms < best) best = ms;
  }
  console.log("RESULT " + JSON.stringify({ ns: (best * 1e6) / (outer * inner), checksum }));
}

function parent() {
  const self = fileURLToPath(import.meta.url);
  const echo = process.env.BENCH_ECHO === "1";
  const fmt = (ns) => ns.toFixed(3).padStart(8);
  console.log(
    `N=${N} ROUNDS=${ROUNDS} REPEAT=${REPEAT} (min sure, ns / ic iterasyon, her varyant ayri surecte)`
  );

  for (const c of cases) {
    console.log(`\n== ${c.name} ==`);
    const results = [];
    for (const [label] of c.variants) {
      let best = null;
      for (let rep = 0; rep < REPEAT; rep++) {
        const p = spawnSync(process.execPath, [...process.execArgv, self], {
          env: { ...process.env, BENCH_CASE: c.name, BENCH_VARIANT: label },
          encoding: "utf8",
          maxBuffer: 512 * 1024 * 1024,
        });
        const out = (p.stdout ?? "") + (p.stderr ?? "");
        if (echo) process.stdout.write(`--- ${c.name} / ${label} ---\n${out}\n`);
        const line = out.split("\n").find((l) => l.startsWith("RESULT "));
        if (!line) {
          console.log(`${label.padEnd(15)} HATA: sonuc yok (exit ${p.status})`);
          continue;
        }
        const r = JSON.parse(line.slice(7));
        if (!best || r.ns < best.ns) best = r;
      }
      if (best) results.push({ label, ...best });
    }
    const naive = results.find((r) => r.label === "hand naive")?.ns;
    const same = results.every((r) => r.checksum === results[0].checksum);
    for (const r of results) {
      const ratio = naive ? ` x${(r.ns / naive).toFixed(2)} (naive'e gore)` : "";
      console.log(`${r.label.padEnd(15)} ${fmt(r.ns)} ns ${ratio}`);
    }
    console.log(same ? "checksum: ayni" : "checksum: FARKLI (!)");
  }
}

if (process.env.BENCH_CASE) {
  child(process.env.BENCH_CASE, process.env.BENCH_VARIANT);
} else {
  parent();
}
