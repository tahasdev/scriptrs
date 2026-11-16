# 0002: Kisitli Rust sozdizimi on yuzu

- Durum: uygulandi (spike)
- Tarih: 2026-11-14
- Ilgili: `docs/examples/demo.rs`, `src/frontend.rs`

> Not: Bu belge ilk on yuz dilimini kaydeder. Kontrol akisi, karsilastirma ve
> mantiksal operatorler, bolme/mod ve guard tabanli indeks kaniti 0003 ile
> eklendi. Asagidaki "desteklenmeyenler" listesi bu tarihsel dilim icindir.

## Baglam

Ilk dilimde IR elle kuruluyordu. Sonraki adim, kaynak dilden IR'ye giden
yolun gercekten calistigini gostermekti. Amac tam bir Rust derleyicisi
yazmak degil; mevcut IR'nin ifade edebildigi kucuk bir kumeyi Rust
sozdizimiyle yazip ayni JS'i uretmek.

Bu dilim, ileride dogrudan `rustc` ve `comet_rt` secenekleriyle
birlestirilebilecek bir sozdizimi sozlesmesini de test eder. Kaynak Rust
alt kumesi degildir; Rust sozdizimli Comet'tir.

## Karar

On yuz `syn` 3.0.10 ile parse eder ve dogrudan mevcut IR'yi kurar.
Ayri bir AST veya tip cikarim katmani yoktur; tip kontrolu yine `emit.rs`
icindedir.

Desteklenen kume:

- `struct` (isimli alanlar, skaler veya daha once tanimli struct alanlari)
- `fn` / `pub fn`; skaler, `&[u8]`, `&[Struct]` parametreleri
- `let`, `let mut`, basit isim pattern'i, tip anotasyonu
- atama ve bilesik atama (`+=`, `-=`, `*=`, bitwise ve shift varyantlari)
- `return`, fonksiyon govdesinin son ifadesi
- `for i in start..end`
- indeks, alan erisimi, `.len()`, fonksiyon cagrisi
- struct literal, `as` cast
- `+ - *`, bitwise `& | ^`, `<< >>`, `<`, `==`
- sayi ve bool literal

Desteklenmeyenler acik hata verir: `if/else`, `while`, `loop`,
`break/continue`, `match`, `/`, `%`, `&&`, `||`, `>`, `>=`, `!=`, `usize`,
`isize`, `i64/u64`, `String`, `Vec`, `&mut`, genericler, `async`, `unsafe`.
Negatif islem yalnizca sayi literalinde desteklenir. Parametre bazli comet
attribute'lari reddedilir; politika fonksiyon seviyesindedir.

## Sinir politikasi

Politika fonksiyon seviyesindedir:

- `pub fn`: disa aktarilir, parametreler varsayilan `Strict`.
- ozel `fn`: ic fonksiyon, parametreler varsayilan `Trusted`.
- `#[comet::wrap]`: tum parametreler `Wrap`.
- `#[comet::trusted]`: tum parametreler `Trusted`.
- `#[comet::refine(lo, hi)]`: yalnizca tek parametreli fonksiyonda ve tam
  sayi parametresinde `Refine(lo, hi)`.

Bu, ilk dilim icin yeterli. Parametre bazli attribute'lar ve struct
parametrelerinde daha ayrintili politikalar sonraki dilime birakildi.

## Indirme kurallari

- Tamsayi literali sonek yoksa `i32`; tip anotasyonu veya beklenen tip varsa
  o tip kullanilir. Ornegin `let x: u8 = 0;` literali `u8` olur.
- `let` uzerindeki tip anotasyonu, baslaticiya `Cast` olarak eklenir. Ayni tip
  ise `Cast` kod uretmez; daraltma kaniti yoksa `emit.rs` reddeder.
- Struct literal alanlari tanim sirasina gore yeniden dizilir. Eksik, fazla
  veya iki kez verilen alan hata verir.
- `for` baslangici ve sonu farkli tam sayi tiplerindeyse, baslangic araligi
  sonun tipine sigiyorsa baslangic o tipe genisletilir. Bu, `0..a.len()`
  yazimini `u32` dongu sayacina baglar. Tersi de aralik kanitiyla mumkundur.
- `.len()` dogrudan `Expr::Len` olur; sonuc `u32` ve `[0, 2^32-1]` araligindadir.
- `a[i]` indeks kaniti yine yalnizca `for i in 0..a.len()` kalibindan gelir.
  Kaynakta baska bir dongu veya elle indeksleme kabul edilmez.
- Bilesik atama yalnizca basit degiskende desteklenir; `a[i] += x` reddedilir.

IR'ye iki kucuk ekleme yapildi:

- `Expr::Bool(bool)`: bool literal ve gelecekteki karsilastirma sonuclari icin.
- `Stmt::For` artik baslangic/son tipleri farkli olabilir; kanit varsa tip
  genisletilir. Mevcut ayni-tip davranisi korunur.

## Dogrulama

- `cargo test`: 35 test, hepsi gecti.
- `docs/tests/semantics.mjs`: 34 kontrol, hepsi `ok`.
- `docs/examples/demo.rs` on yuzden gecirildiginde uretilen JS, elle kurulmus
  IR demosunun ciktisiyla **birebir ayni**. Karsilastirma
  `frontend::tests::demo_matches_hand_built_ir` testinde ve
  `cargo run -- --ir-demo` ciktisinda yapilir.

## Riskler

- `#[comet::...]` attribute'lari rustc tarafindan taninmaz. Dogrudan `rustc`
  yolu icin bunlari kabul eden bir proc-macro crate'i veya ayri bir isaretleme
  bicimi gerekir.
- Tip yonlendirmesi kismidir. Ornegin `u8` bir degiskenle `0 < x`
  karsilastirmasinda `0` varsayilan `i32` kalabilir; acik sonek gerekebilir.
  Karsilastirma dilimi genisletilirken bu cozulmeli.
- `usize`, `i64`, tasma ve cast semantigi Rust'tan bilincli olarak farklidir.
  Ayni kaynak dosyanin dogrudan `rustc` ile ayni sonucu vermesi beklenmez.
  Ornegin Rust'ta `-1 as u8` 255'tir; Comet'te aralik kaniti olmadigi icin
  reddedilir.
- Struct alanlari yalnizca daha once tanimli struct'lara referans verebilir;
  ileri referans ve karsilikli bagimlilik yok.
- Dizi indeksinde runtime sinir kontrolu yoktur. Kanit yoksa derleme reddedilir.
- `let` anotasyonu `Cast` ile uygulanir; kaynak ile hedef ayni tip degilse
  `emit.rs` kurallari gecerlidir. Bu, Rust'in `as` disi otomatik donusumlerini
  taklit etmez.

## Sonraki adimlar

1. Kontrol akisi: `if/else`, `while`, `break/continue`, karsilastirma ve
   mantiksal operatorler, bolme/mod, dal bazli aralik birlesimi.
2. Guard tabanli indeks kaniti: `if i < a.len()` sonrasi `a[i]` gibi.
3. Parametre bazli politika attribute'lari.
4. Struct ileri referanslari ve ic ice struct alanlari.
5. `#[comet::...]` icin proc-macro crate'i; dogrudan `rustc` / `comet_rt`
   profillerinin somutlastirilmasi.
