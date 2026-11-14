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

## Yapi
- `src/types.rs`: tipler ve daraltma kaliplari
- `src/range.rs`: i128 tabanli aralik analizi
- `src/ir.rs`: IR ve sinir politikasi (struct tanimlari dahil)
- `src/emit.rs`: tip kontrolu + JS uretimi + testler
- `docs/`: kararlar ve olcum kayitlari (`docs/README.md`)
- `docs/tests/`: semantik testler ve bench betikleri

## Yol haritasi
- Parser / on yuz (IR'i elle kurmak yerine kaynak dilden uretmek)
- i64/u64 stratejisi (f64 + 53 bit kaniti, BigInt veya hi/lo)
- u32'yi sicak yolda int32 bit deseni olarak tutma
- Struct ve typed array: ilk dilim tamam (`u8[]`, sabit duzenli `Struct`).
  I32/f64 dizi, struct dizisi tahsisi ve alan yazma sonraki dilim.
  Bkz. `docs/decisions/0001-typed-array-struct-slice.md`.
- `StructArr` sinirinda opsiyonel sekil dogrulamasi
- i32 toplama ucurumu icin aralik kanitli biriktirme arastirmasi
