// Uretilen JS'in anlamsal (semantik) kontrolu: wrap, guard, hata tipleri.
import * as g from "../../dev/out/generated.mjs";

let fails = 0;
const t = (name, cond) => {
  if (!cond) {
    fails++;
    console.log("FAIL", name);
  } else {
    console.log("ok  ", name);
  }
};
const throws = (fn, C) => {
  try {
    fn();
    return false;
  } catch (e) {
    return e instanceof C;
  }
};

// addU8: u8, Strict
t("addU8(1,2) === 3", g.addU8(1, 2) === 3);
t("addU8 wraps 200+100 -> 44", g.addU8(200, 100) === 44);
t("addU8 rejects 256", throws(() => g.addU8(256, 0), TypeError));
t("addU8 rejects -1", throws(() => g.addU8(-1, 0), TypeError));
t("addU8 rejects 1.5", throws(() => g.addU8(1.5, 0), TypeError));
t("addU8 rejects string '5'", throws(() => g.addU8("5", 1), TypeError));

// dbl: i32 in 0..=100, Refine
t("dbl(50) === 100", g.dbl(50) === 100);
t("dbl(100) === 200", g.dbl(100) === 200);
t("dbl rejects 101", throws(() => g.dbl(101), RangeError));
t("dbl rejects -1", throws(() => g.dbl(-1), RangeError));
t("dbl rejects 1.5", throws(() => g.dbl(1.5), RangeError));

// mulWrap: i32, Wrap
t("mulWrap(3,4) === 12", g.mulWrap(3, 4) === 12);
t("mulWrap(65536,65536) === 0", g.mulWrap(65536, 65536) === 0);
t("mulWrap(2**31,1) wraps", g.mulWrap(2 ** 31, 1) === -2147483648);
t("mulWrap(2**31+5,1) wraps", g.mulWrap(2 ** 31 + 5, 1) === -2147483643);
t("mulWrap(46341,46341) wraps like imul", g.mulWrap(46341, 46341) === Math.imul(46341, 46341));

// loopSum: sinirda Strict guard, iceride for dongusu + ic fonksiyon (step)
const refStep = (acc, i) => ((acc ^ i) + i) | 0;
const refLoop = (n) => {
  let acc = 0;
  for (let i = 0; i < n; i++) acc = refStep(acc, i);
  return acc;
};
t("loopSum(0) === 0", g.loopSum(0) === 0);
t("loopSum(-5) === 0 (dongu calismaz)", g.loopSum(-5) === 0);
t("loopSum(1) === ref", g.loopSum(1) === refLoop(1));
t("loopSum(10) === ref", g.loopSum(10) === refLoop(10));
t("loopSum(1000) === ref", g.loopSum(1000) === refLoop(1000));
t("loopSum(100000) === ref", g.loopSum(100000) === refLoop(100000));
t("loopSum rejects 1.5", throws(() => g.loopSum(1.5), TypeError));
t("loopSum rejects string '5'", throws(() => g.loopSum("5"), TypeError));
t("loopSum rejects 2**31", throws(() => g.loopSum(2 ** 31), TypeError));

// sumU8: u8 typed array, Strict sinir, dongu siniriyla kanitli indeks
const u8ref = (a) => {
  let s = 0;
  for (let i = 0; i < a.length; i++) s = (s + a[i]) | 0;
  return s;
};
const u8 = new Uint8Array(1000);
for (let i = 0; i < u8.length; i++) u8[i] = (i * 37) & 255;
t("sumU8 === ref", g.sumU8(u8) === u8ref(u8));
t("sumU8 empty", g.sumU8(new Uint8Array(0)) === 0);
t("sumU8 rejects Array", throws(() => g.sumU8([1, 2, 3]), TypeError));
t("sumU8 rejects null", throws(() => g.sumU8(null), TypeError));
t("sumU8 rejects Uint16Array", throws(() => g.sumU8(new Uint16Array(3)), TypeError));

// sumPoints: sabit duzenli struct dizisi, Trusted sinir
const pts = [];
for (let i = 0; i < 5000; i++) pts.push({ x: i & 1023, y: (i * 3) & 1023 });
const ptref = (a) => {
  let s = 0;
  for (let i = 0; i < a.length; i++) {
    const p = a[i];
    s = (s + p.x + p.y) | 0;
  }
  return s;
};
t("sumPoints === ref", g.sumPoints(pts) === ptref(pts));
t("sumPoints empty", g.sumPoints([]) === 0);

// makePoint: sabit duzen, alan sirasi korunur
const p = g.makePoint(3, 4);
t("makePoint fields", p.x === 3 && p.y === 4);
t("makePoint wraps", g.makePoint(2 ** 31, 1).x === -2147483648);

// readU8: guard tabanli indeks kaniti; sinir disi 0 dondurur.
t("readU8 in bounds", g.readU8(u8, 37) === u8[37]);
t("readU8 last", g.readU8(u8, u8.length - 1) === u8[u8.length - 1]);
t("readU8 out of bounds -> 0", g.readU8(u8, u8.length) === 0);
t("readU8 empty -> 0", g.readU8(new Uint8Array(0), 0) === 0);
t("readU8 rejects negative", throws(() => g.readU8(u8, -1), TypeError));
t("readU8 rejects fractional", throws(() => g.readU8(u8, 1.5), TypeError));

// skipFive: while + continue/break.
const skipRef = (n) => {
  let i = 0;
  let s = 0;
  while (i < n) {
    i++;
    if (i === 5) continue;
    if (i > 10) break;
    s += i;
  }
  return s;
};
for (const n of [0, 1, 3, 5, 10, 11, 12, 100]) {
  t(`skipFive(${n}) === ref`, g.skipFive(n) === skipRef(n));
}
t("skipFive rejects negative", throws(() => g.skipFive(-1), TypeError));
t("skipFive rejects fractional", throws(() => g.skipFive(1.5), TypeError));

// divRem: sifir disi kanitlanamadigi icin helper'lar; sifir bolen RangeError.
t("divRem(7,3) === 3", g.divRem(7, 3) === 3);
t("divRem(-7,3) === -3", g.divRem(-7, 3) === -3);
t("divRem(7,-3) === -1", g.divRem(7, -3) === -1);
t("divRem(1,0) throws RangeError", throws(() => g.divRem(1, 0), RangeError));
t("divRem(0,0) throws RangeError", throws(() => g.divRem(0, 0), RangeError));
t("divRem rejects fractional", throws(() => g.divRem(1.5, 2), TypeError));
t("divRem rejects out-of-range", throws(() => g.divRem(2 ** 31, 1), TypeError));

// between: mantiksal operatorler ve degil.
t("between(5,0,10)", g.between(5, 0, 10) === true);
t("between(0,0,10)", g.between(0, 0, 10) === true);
t("between(10,0,10)", g.between(10, 0, 10) === true);
t("between(11,0,10)", g.between(11, 0, 10) === false);
t("between rejects negative", throws(() => g.between(-1, 0, 10), TypeError));

console.log(fails === 0 ? "SEMANTICS OK" : `SEMANTICS FAILED (${fails})`);
process.exit(fails === 0 ? 0 : 1);
