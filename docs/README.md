# Comet dokumanlari

Bu dizin, kararlarin, olcumlerin ve calistirilabilir testlerin surumlenmis
kaydidir. Uretilen JS `dev/out` altinda kalir (build ciktisi); testler ve
benchmark betikleri `docs/tests` altindadir.

## Icerik

- `examples/demo.rs`: kisitli Rust sozdizimi on yuz ornegi.
- `tests/semantics.mjs`: uretilen fonksiyonlarin semantik testleri.
- `tests/bench.mjs`: skaler uretilen vs elle yazilmis JS olcumu.
- `tests/bench-array.mjs`: dizi/nesne temsilleri ve ilk dilim olcumu.
- `benchmarks/scalar-baseline.md`: skaler fonksiyonlarda uretilen vs elle
  yazilmis JS, sinir dogrulamasinin maliyeti.
- `benchmarks/array-baseline.md`: dizi/nesne temsillerinin taban cizgisi, i32
  ucurumu ve ilk dilim karsilastirmasi.
- `decisions/0001-typed-array-struct-slice.md`: u8 typed array + struct ilk
  diliminin kapsami, kanit kurallari ve sinirlari.
- `decisions/0002-restricted-rust-frontend.md`: kisitli Rust sozdizimi on
  yuzunun kapsami, indirme kurallari ve sinirlari.
- `decisions/0003-control-flow-slice.md`: `if/else`, `while`, `break/continue`,
  karsilastirma/mantiksal operatorler, bolme/mod ve guard tabanli indeks
  kanitinin kapsami ve sinirlari.

## Calistirma

```
cargo test
cargo run -- dev/out/generated.mjs
cargo run -- docs/examples/demo.rs dev/out/generated.mjs
cargo run -- --ir-demo dev/out/ir-demo.mjs
node docs/tests/semantics.mjs
node docs/tests/bench-array.mjs
node docs/tests/bench.mjs
```

Varsayilan `cargo run`, `docs/examples/demo.rs` kaynagini on yuzden gecirir.
`--ir-demo` ayni fonksiyonlari elle kurulmus IR ile uretir; iki ciktinin
ayni olmasi beklenir.

`bench-array.mjs` ortam degiskenleri:

- `ARRAY_N` (varsayilan 10M): sayisal dizi elemani
- `ARRAY_N_OBJ` (varsayilan 2M): nesne dizisi elemani
- `ARRAY_ROUNDS` (varsayilan 9): isinma sonrasi tur sayisi
- `ARRAY_REPEAT` (varsayilan 3): surec tekrari
- `ARRAY_ECHO=1`: cocuk surec ciktisini aynen yaz

## Olcum ilkeleri

- Her vaka ayri Node surecinde olculur; JIT feedback varyantlar arasinda paylasilmaz.
- Isinma sonrasi turlar; tekrarlar ic ice gecirilir, boylece termal/frekans kaymasi
  tek bir vakaya yikilmaz.
- Karar metrigi medyandir. `min` tek bir sansli surecten gelebilir; ozellikle nesne
  vakalarinda min ile medyan arasinda 2x fark gorulebilir.
- Mutlak ns yerine oranlara bakilir. Makine durumu (Defender, guc plani, turbo)
  olcumle birlikte kaydedilir.
- Kucuk farklar (yuzde 10 alti) icin sabit frekans ve daha cok tekrar gerekir.
