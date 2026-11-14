// Dizi/nesne is yuku taban cizgisi.
//
// Soru: "normal JS" bu desenlerde ne kadar hizli ve hangi temsil ne kazandiriyor?
// Henuz IR'de dizi/nesne yok; bu yuzden burada "generated" kolonu yok. Amac,
// typed array / struct uretiminin hedefleyecegi sayilari olcmek.
//
// Metodoloji bench.mjs ile ayni: her vaka AYRI Node isleminde olculur
// (feedback paylasilmaz), isinma sonrasi ROUNDS turun en iyisi alinir,
// REPEAT ayri surecte tekrarlanip en iyisi raporlanir. Birim: ns / eleman.
//
// Karar metrigi MEDYAN. "min" tek bir sansli turdan gelebilir; ozellikle
// nesne vakalarinda min ile medyan arasinda 2x fark gorulebilir.
//
// NOT (i32): `s = (s + a[i]) | 0` deseninde V8, feedback'e gore int32 toplama
// (`addl`) ya da float64 toplama + geri cevirme (`vcvtlsi2sd/vaddsd/vcvttsd2siq`)
// uretir. Tam aralikli i32 verisinde ikincisi secilir ve ~4x yavas olur.
// Bu bir deopt degil; elle yazilmis ayni JS de ayni davranisi gosterir.
//
// Ortam degiskenleri:
//   ARRAY_N        sayisal dizi elemani (varsayilan 10M)
//   ARRAY_N_OBJ    nesne dizisi elemani (varsayilan 2M)
//   ARRAY_ROUNDS   tur sayisi (varsayilan 9)
//   ARRAY_REPEAT   surec tekrari (varsayilan 3)
//   ARRAY_ECHO=1   cocuk ciktisini aynen yaz (trace icin)
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import * as gen from "../../dev/out/generated.mjs";

const N = Number(process.env.ARRAY_N ?? 10_000_000);
const N_OBJ = Number(process.env.ARRAY_N_OBJ ?? 2_000_000);
const ROUNDS = Number(process.env.ARRAY_ROUNDS ?? 9);
const REPEAT = Number(process.env.ARRAY_REPEAT ?? 3);
const WARM = 3;

const fillU8 = (n) => {
  const a = new Uint8Array(n);
  for (let i = 0; i < n; i++) a[i] = (i * 31 + 7) & 255;
  return a;
};
const fillI32 = (n) => {
  const a = new Int32Array(n);
  for (let i = 0; i < n; i++) a[i] = (i * 2654435761) | 0;
  return a;
};
const fillF64 = (n) => {
  const a = new Float64Array(n);
  for (let i = 0; i < n; i++) a[i] = i * 0.5 + 1;
  return a;
};
// new Array(n) + index atamasi HOLEY kalir; push ile PACKED_SMI_ELEMENTS elde edilir.
const fillSmi = (n) => {
  const a = [];
  for (let i = 0; i < n; i++) a.push((i * 31 + 7) & 1023);
  return a;
};
const v = (i) => (i * 31 + 7) & 1023;

const objMono = (n) => {
  const a = [];
  for (let i = 0; i < n; i++) {
    const x = v(i);
    a.push({ x, y: (x * 3) & 1023 });
  }
  return a;
};
// Iki farkli hidden class: ayni alanlar + fazladan tag.
const objPoly = (n) => {
  const a = [];
  for (let i = 0; i < n; i++) {
    const x = v(i);
    if ((i & 1) === 0) a.push({ x, y: (x * 3) & 1023 });
    else a.push({ x, y: (x * 3) & 1023, tag: i & 7 });
  }
  return a;
};
// Bes farkli hidden class: V8 megamorfik alan erisimine duser.
const objMega = (n) => {
  const a = [];
  for (let i = 0; i < n; i++) {
    const x = v(i);
    const y = (x * 3) & 1023;
    switch (i % 5) {
      case 0: a.push({ x, y }); break;
      case 1: a.push({ x, y, a0: 1 }); break;
      case 2: a.push({ x, y, a0: 1, a1: 2 }); break;
      case 3: a.push({ x, y, a0: 1, a1: 2, a2: 3 }); break;
      default: a.push({ x, y, a0: 1, a1: 2, a2: 3, a3: 4 }); break;
    }
  }
  return a;
};

const sumOver = (a) => {
  let s = 0;
  for (let i = 0; i < a.length; i++) s = (s + a[i]) | 0;
  return s;
};
const sumFields = (a) => {
  let s = 0;
  for (let i = 0; i < a.length; i++) {
    const o = a[i];
    s = (s + o.x + o.y) | 0;
  }
  return s;
};

const cases = [
  {
    name: "u8 sum",
    n: () => N,
    setup: fillU8,
    run: sumOver,
  },
  {
    name: "gen u8 sum",
    n: () => N,
    setup: fillU8,
    run: gen.sumU8,
  },
  {
    name: "i32 sum",
    n: () => N,
    setup: fillI32,
    run: sumOver,
  },
  {
    name: "f64 sum",
    n: () => N,
    setup: fillF64,
    run: (a) => {
      let s = 0;
      for (let i = 0; i < a.length; i++) s += a[i];
      return s;
    },
  },
  {
    name: "smi sum",
    n: () => N,
    setup: fillSmi,
    run: sumOver,
  },
  {
    name: "u8 scale",
    n: () => N,
    setup: (n) => ({ src: fillU8(n), dst: new Uint8Array(n) }),
    run: ({ src, dst }) => {
      for (let i = 0; i < src.length; i++) dst[i] = (src[i] * 3) & 255;
      return dst[0] + dst[src.length >> 1] + dst[src.length - 1];
    },
  },
  {
    name: "soa i32",
    n: () => N,
    setup: (n) => ({ xs: fillI32(n), ys: fillI32(n) }),
    run: ({ xs, ys }) => {
      let s = 0;
      for (let i = 0; i < xs.length; i++) s = (s + xs[i] + ys[i]) | 0;
      return s;
    },
  },
  {
    name: "obj mono",
    n: () => N_OBJ,
    setup: objMono,
    run: sumFields,
  },
  {
    name: "gen obj mono",
    n: () => N_OBJ,
    setup: objMono,
    run: gen.sumPoints,
  },
  {
    name: "obj poly",
    n: () => N_OBJ,
    setup: objPoly,
    run: sumFields,
  },
  {
    name: "obj mega",
    n: () => N_OBJ,
    setup: objMega,
    run: sumFields,
  },
];

function child(caseName) {
  const c = cases.find((x) => x.name === caseName);
  const n = c.n();
  const data = c.setup(n);
  for (let r = 0; r < WARM; r++) c.run(data);
  let best = Infinity;
  let checksum = 0;
  for (let r = 0; r < ROUNDS; r++) {
    const t0 = performance.now();
    checksum = c.run(data);
    const ms = performance.now() - t0;
    if (ms < best) best = ms;
  }
  console.log("RESULT " + JSON.stringify({ ns: (best * 1e6) / n, checksum }));
}

// Tekrarlari vaka bazinda bloklamak termal/frekans kaymasini tek vakaya yikar.
// Bu yuzden dis dongu tekrar, ic dongu (karisik sirada) vakalar.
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
  const echo = process.env.ARRAY_ECHO === "1";
  console.log(
    `N=${N} N_OBJ=${N_OBJ} ROUNDS=${ROUNDS} REPEAT=${REPEAT} (ns / eleman, her vaka ayri surecte, tekrarlar ic ice)`
  );
  const ns = new Map(cases.map((c) => [c.name, []]));
  const sums = new Map();

  for (let rep = 0; rep < REPEAT; rep++) {
    for (const c of shuffled(cases, rep + 1)) {
      const p = spawnSync(process.execPath, [...process.execArgv, self], {
        env: { ...process.env, ARRAY_CASE: c.name },
        encoding: "utf8",
        maxBuffer: 512 * 1024 * 1024,
      });
      const out = (p.stdout ?? "") + (p.stderr ?? "");
      if (echo) process.stdout.write(`--- ${c.name} (rep ${rep}) ---\n${out}\n`);
      const line = out.split("\n").find((l) => l.startsWith("RESULT "));
      if (!line) {
        console.log(`${c.name.padEnd(12)} HATA: sonuc yok (exit ${p.status})`);
        continue;
      }
      const r = JSON.parse(line.slice(7));
      ns.get(c.name).push(r.ns);
      sums.set(c.name, r.checksum);
    }
  }

  const rows = cases
    .map((c) => ({ name: c.name, xs: ns.get(c.name), checksum: sums.get(c.name) }))
    .filter((r) => r.xs.length > 0);
  const base = Math.min(...rows.map((r) => median(r.xs)));
  console.log("");
  console.log("vaka          min ns   medyan ns   medyan/base   checksum");
  for (const r of rows) {
    const min = Math.min(...r.xs);
    const med = median(r.xs);
    console.log(
      `${r.name.padEnd(12)} ${min.toFixed(3).padStart(7)}   ${med
        .toFixed(3)
        .padStart(9)}   x${(med / base).toFixed(2).padStart(5)}        ${r.checksum}`
    );
  }
}

if (process.env.ARRAY_CASE) {
  child(process.env.ARRAY_CASE);
} else {
  parent();
}
