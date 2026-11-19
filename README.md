# Comet (Rust)

Tipli bir IR'dan **idiomatic, deopt-dostu JS** ureten derleyici cekirdegi.

## Tasarim ilkeleri
- Skaler tipler: `i8 i16 i32 u8 u16 u32 f32 f64 bool` (i64/u64 henuz yok, bkz. Yol haritasi).
- Ic kodda tipten tipe gecis **kanitlanir** (aralik analizi); kanitlanan yerde `|0`, `& 255` vb. yazilmaz.
- Sinirda (disaridan gelen deger) guard uretilir. Politika sozdiziminde gelistiricide:
  - `Strict`: tipe uymuyorsa hata
  - `Wrap`: degeri sarar
  - `Refine(lo, hi)`: aralik kontrolu, ic analize girer
  - `Trusted`: guard yok (unsafe benzeri)
- Cikti JS: sabit tipli, monomorfik, hidden class'i degismeyen kod hedeflenir.

## Calistirma
```
cargo run
cargo test
```

Varsayilan akis `docs/examples/demo.rs` dosyasini kisitli Rust sozdiziminden
okur ve `dev/out/generated.mjs` uretir.

```
cargo run -- dev/out/generated.mjs
cargo run -- docs/examples/demo.rs dev/out/generated.mjs
cargo run -- --ir-demo dev/out/ir-demo.mjs
node docs/tests/semantics.mjs
node docs/tests/bench-control.mjs
```

`--ir-demo` elle kurulmus IR demosunu kullanir. Iki ciktinin ayni olmasi
on yuzun mevcut IR'ye dogru indirdigini dogrular.

## On yuz (ilk dilim)

`src/frontend.rs`, `syn` ile kisitli bir Rust sozdizimini mevcut IR'ye indirir.
Bu bir Rust alt kumesi degil, Rust sozdizimli Comet'tir: ayni yazim farkli
semantik tasiyabilir.

Desteklenenler:

- `struct` (isimli alanlar, skaler/struct alanlari)
- `fn` / `pub fn`, skaler ve `&[u8]` / `&[Struct]` parametreleri
- `let`, `let mut`, basit isim pattern'i, tip anotasyonu
- atama ve bilesik atama (`+=`, `-=`, `*=`, `/=`, `%=`, bitwise ve shift
  varyantlari)
- `return`, blok sonu ifadesi
- `if/else`, `while`, `break`, `continue` (etiketsiz; statement olarak)
- `for i in start..end`
- indeks, alan erisimi, `.len()`, fonksiyon cagrisi
- struct literal, `as` cast
- `+ - * / %`, bitwise `& | ^`, `<< >>`
- `< <= > >= == !=`, mantiksal `&& || !`

Sinir politikasi fonksiyon attribute'lari ile verilir:

```rust
#[comet::wrap]
pub fn mulWrap(a: i32, b: i32) -> i32 { a * b }

#[comet::refine(0, 100)]
pub fn dbl(x: i32) -> i32 { x + x }

#[comet::trusted]
pub fn sumPoints(a: &[Point]) -> i32 { /* ... */ }
```

- `pub fn`: disa aktarilir, varsayilan `Strict`.
- ozel `fn`: ic fonksiyon, varsayilan `Trusted` (guard yok).
- `#[comet::wrap]`: tum parametreleri `Wrap` yapar.
- `#[comet::trusted]`: tum parametreleri `Trusted` yapar.
- `#[comet::refine(lo, hi)]`: yalnizca tek parametreli fonksiyonda, tam sayi
  parametresini `Refine(lo, hi)` yapar.

Bu dilimde `loop`, `match`, `if let`, etiketli `break`/`continue`,
`break value`, `usize`, `isize`, `i64/u64`, `String`, `Vec`, dilim disi
referanslar ve borrow checking yoktur. Negatif islem yalnizca sayi
literalinde desteklenir; `!x` mantiksal degil olarak vardir. Parametre bazli
comet attribute'lari reddedilir; politika fonksiyon seviyesindedir.

Dizi indeksi iki yoldan kanitlanir:

- `for i in 0..a.len()` dongu sayaci
- `if i < a.len()` (isaretli tiplerde ayrica `i >= 0`) guard'i

Kanit yalnizca indeks ve dizi basit degiskenken, `a` degismezken ve indeks
degiskenine/diziye atama kaniti bozmuyorken gecerlidir. Aksi halde derleme
reddedilir. Tam sayi `/` ve `%` sifira bolmede helper ile `RangeError`
firlatir; kanitli sifir-disi bolmeler helper'siz uretilir. Tasma davranisi
wrapping'dir ve Rust'tan bilincli olarak farklidir.

Kontrol akisi diliminin performans olcumu, uretilen kodun elle yazilmis
guard'li JS ile paritede oldugunu gosterdi. Olculebilir maliyet codegen
biciminden degil, sinir guard'larindan ve sifir kontrolunden geliyor:
`docs/benchmarks/control-flow-baseline.md`.

Ayrintilar: `docs/decisions/0002-restricted-rust-frontend.md` ve
`docs/decisions/0003-control-flow-slice.md`.

## Yapi
- `src/types.rs`: tipler ve daraltma kaliplari
- `src/range.rs`: i128 tabanli aralik analizi
- `src/ir.rs`: IR ve sinir politikasi (struct tanimlari dahil)
- `src/emit.rs`: tip kontrolu + JS uretimi + testler
- `src/frontend.rs`: kisitli Rust sozdizimi -> IR
- `src/demo.rs`: elle kurulmus IR demosu (`--ir-demo`)
- `docs/examples/demo.rs`: on yuz ornek kaynagi
- `docs/`: kararlar ve olcum kayitlari (`docs/README.md`)
- `docs/tests/`: semantik testler ve bench betikleri

## Yol haritasi
- Kontrol akisi: tamam (`if/else`, `while`, `break/continue`, karsilastirma ve
  mantiksal operatorler, bolme/mod, dal bazli aralik birlesimi, guard tabanli
  indeks kaniti). Bkz. `docs/decisions/0003-control-flow-slice.md`.
- Kontrol akisi performans olcumu: tamam (`docs/tests/bench-control.mjs`,
  `docs/benchmarks/control-flow-baseline.md`).
- Guard kanitini genisletme: `a.len() - 1`, cast'li indeks ve iki parcali
  sifir-disi araliklar.
- Parametre bazli politika attribute'lari (`#[comet::wrap(param)]` vb.).
- Struct'larin ileri referanslari ve ic ice struct alanlari.
- `#[comet::...]` attribute'larini rustc icin kabul eden proc-macro crate'i;
  dogrudan rustc / `comet_rt` yollarinin somutlastirilmasi.
- i64/u64 stratejisi (f64 + 53 bit kaniti, BigInt veya hi/lo)
- u32'yi sicak yolda int32 bit deseni olarak tutma
- Struct ve typed array: ilk dilim tamam (`u8[]`, sabit duzenli `Struct`).
  I32/f64 dizi, struct dizisi tahsisi ve alan yazma sonraki dilim.
  Bkz. `docs/decisions/0001-typed-array-struct-slice.md`.
- `StructArr` sinirinda opsiyonel sekil dogrulamasi
- i32 toplama ucurumu icin aralik kanitli biriktirme arastirmasi
