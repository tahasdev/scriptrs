# 0001: Typed array ve struct ilk dilimi

- Durum: uygulandi
- Tarih: 2026-11-14
- Ilgili: `docs/benchmarks/array-baseline.md`

## Baglam

Skaler tiplerde uretilen JS, elle yazilmis guard'li JS ile pariteye ulasti.
Sonraki hedef "belli yerlerde gercek tiplerden yararlanmak": dizi ve nesne
is yuklerinde de normal JS'den kaybetmemek.

Iki secenek vardi:

1. Sinir modelini tamamlamak (checked + unchecked cifti). Bu, cagri basina
   guard maliyetini degistirmez; yalnizca uretilen cagiranlarin guard'i bir kez
   gecmesini saglar.
2. Dizi/nesne temsilleri eklemek (typed array, sabit duzenli struct).

Olcumler 1'in mevcut bench sayilarini oynatmadigini, 2'nin ise gercek is
yuklerinde belirleyici oldugunu gosterdi. Ilk dilim 2'ye ayrildi.

## Karar

Ilk dilimde su minimal kume uygulandi:

- `Ty::U8Arr`: `Uint8Array`, eleman tipi u8.
- `Ty::Struct(id)`: nominal, sabit duzenli struct. Alan sirasi `StructDef` ile
  tanimlidir ve olusturma/erisim bu sirayi korur.
- `Ty::StructArr(id)`: sabit duzenli struct dizisi (duz JS `Array`).
- `Ty::Cast`: aralik kanitina dayali tip donusumu.

IR dugumleri:

- `Expr::NewArr(Ty, len)`: su an yalnizca `U8Arr`, negatif olmayan uzunluk.
- `Expr::Len(arr)`: `u32`, aralik `[0, 2^32-1]`.
- `Expr::Index(arr, idx)`: eleman okuma; indeks kaniti zorunlu.
- `Expr::NewStruct(id, vals)`: alan sirasi `StructDef` ile ayni.
- `Expr::Field(obj, name)`: struct alan okuma.
- `Expr::Cast(e, ty)`: genisletme bedava; daraltma yalnizca kaynak aralik
  hedef tipe sigiyorsa.
- `Stmt::IndexSet(arr, idx, val)`: eleman yazma; indeks kaniti ayni.

## Indeks kaniti

`a[i]` erisimi, yalnizca su kalip kanitlanmissa kabul edilir:

```
for (let i = 0; i < a.length; i++) { ... a[i] ... }
```

Kurallar:

- Dongu baslangici negatif olamaz (`start.range.lo >= 0`).
- `a` degismez olmali (parametre veya `Let`); `Var` ise kanit yok.
- Dongu sonu `Len(a)` olmali ve dongu degiskeni o dongunun sayaci olmali.
- Ayni isimli dongu sayaci, dongu govdesinde degistirilemez (`mutable: false`).
- Kanit yoksa derleme hatasi: `IndexNotProven`.

Gerekce: `a.length` donguden once bir kez `i$e` degiskenine alinir. Typed array
uzunlugu degismez. Duz `Array` icin de IR'de uzunlugu buyuten bir islem yoktur
(`push` yok, `IndexSet` yalnizca mevcut indekse yazar). Bu nedenle `i < i$e`
esittir `i < a.length`.

`Len` neden u32: JS dizi uzunlugu en fazla 2^32-1 olabilir. i32 kabul etmek,
uzunluk 2^31'i astiginda sessiz bir seslik hatasi uretirdi. u32 ile ek uzunluk
guard'i gerekmez. Dizi dongulerinde sayac tipi `Ty::U32` olur; `i++` son turda
2^32-1'e ulasir ve kosul yanlis olup dongu biter, sarma olmaz.

## Sinir politikasi

- `U8Arr`, `Strict`/`Wrap`: `a instanceof Uint8Array` kontrolu. Wrap, dizi icin
  anlamsiz oldugundan ayni kontrolu kullanir.
- `U8Arr`, `Trusted`: guard yok; uzunlugun 2^32-1'i asmayacagi gelistirici
  sorumlulugundadir (JS'te pratikte asilamaz).
- `Struct`: yalnizca `Trusted`. Alan tipi/sekli dogrulanmaz; cagiran garanti eder.
- `StructArr`: yalnizca `Trusted`. Elemanlarin ayni hidden class'ta olmasi
  cagiranin sorumlulugundadir. Alan erisimi bu varsayimla monomorfik kalir.
- Dizi/struct parametrelerde `Refine` reddedilir (`InvalidRefinement`).

`StructArr` icin `Array.isArray` veya eleman sekli kontrolu bilincli olarak
eklenmedi: eleman basina kontrol, kazanci goturur. Bu, `Trusted` sozlesmesinin
bilinen siniridir.

## Sonuclar

- `cargo test`: 27 test, hepsi gecti.
- `docs/tests/semantics.mjs`: 34 kontrol, hepsi `ok`.
- `bench-array.mjs` (medyan ns/eleman, ayni veri ve checksum):

| vaka | elle yazilmis | uretilen | fark |
|---|---:|---:|---:|
| u8 sum | 1.315 | 1.370 | +4.2% |
| obj mono | 6.018 | 6.120 | +1.7% |

Uretilen dongulerde guard veya sinir kontrolu yok. Farklar kosu gurultusu
icinde; hedef olan "elle yazilmis mono JS ile parite" saglandi.

Ornek cikti:

```js
export function sumU8(a) {
  if (!(a instanceof Uint8Array)) throw new TypeError("a: Uint8Array bekleniyor");
  let s = 0;
  for (let i = 0, i$e = a.length; i < i$e; i++) {
    s = ((s + a[i]) | 0);
  }
  return s;
}

export function sumPoints(a) {
  let s = 0;
  for (let i = 0, i$e = a.length; i < i$e; i++) {
    let p = a[i];
    s = ((((s + p.x) | 0) + p.y) | 0);
  }
  return s;
}

export function makePoint(x, y) {
  x = (x | 0);
  y = (y | 0);
  return { x: x, y: y };
}
```

## Riskler

- `StructArr` sinirinda eleman sekli dogrulanmiyor. Yanlis sekilli bir dizi
  gecirilirse alan erisimi `undefined` uretir ve sonuc NaN olabilir.
- Duz `Array` uzunlugunun dongu icinde degismedigi varsayilir. IR'de uzunlugu
  buyuten islem yok; bu varsayim gelecekte `push` eklenirse yeniden gozden
  gecirilmelidir.
- `NewArr` yalnizca u8 destekler. i32/f64 typed array ve struct dizisi tahsisi
  henuz yok.
- Struct alanina yazma (`FieldSet`) yok.
- `Cast` yalnizca aralik kanitli tam sayi donusumlerini ve f32/f64 gecislerini
  destekler.

## Sonraki adimlar

1. `Ty::I32Arr` / `Ty::F64Arr` ve `NewArr` genellemesi.
2. Struct tahsisi ve struct dizisi olusturma (`new Array` + doldurma dongusu).
3. `FieldSet` (sabit duzen korunarak).
4. `StructArr` sinirinda opsiyonel sekil dogrulamasi (ornegin gizli shape token).
5. i32 toplama ucurumu icin aralik kanitli biriktirme arastirmasi; 2^53
   hassasiyet siniri korunarak.
6. Uretilen dizi vakalarini ana `bench.mjs` akisina baglamak.
