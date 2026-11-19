# 0003: Kontrol akisi dilimi

- Durum: uygulandi (spike)
- Tarih: 2026-11-17
- Ilgili: `src/ir.rs`, `src/emit.rs`, `src/frontend.rs`, `docs/examples/demo.rs`

## Baglam

Onceki dilimde IR yalnizca duz statement dizisi ve `for i in start..end`
dongusunu ifade edebiliyordu. Bu dilim, kaynak sozdizimini gercek program
parcalarina yaklastirmak icin dallanma, dongu kontrolu, karsilastirma,
mantiksal operatorler ve bolme/mod ekler.

Amac yine tam Rust degil; Rust sozdizimli Comet'in mevcut IR ile ifade
edilebilen bir alt kumesini genisletmek. Rust'tan bilincli olarak sapan
noktalar asagida ayrica belirtilir.

## IR eklemeleri

- `Stmt::If { cond, then, else_ }`
- `Stmt::While { cond, body }`
- `Stmt::Break`, `Stmt::Continue`
- `BinOp::Div`, `Rem`, `Le`, `Gt`, `Ge`, `Ne`, `LogicalAnd`, `LogicalOr`
- `Expr::Not` ve `Expr::logical_not` kurucusu

`if/else`, `while`, `break` ve `continue` statement'tir; bu dilimde deger
ureten ifade olarak kullanilamaz. `break`/`continue` etiketi ve `break value`
reddedilir. `loop` ve `match` hala yoktur.

## Akis modeli

`emit_block` artik yalnizca "return ile bitti mi" sorusunu degil, su iki
bilgiyi tasiyan `Flow` degerini dondurur:

- `falls_through`: blok sonundan sonraki statement'a dusulebilir mi?
- `returns`: blok her yolunda fonksiyondan `return` ile mi ayriliyor?

Kurallar:

- `return`, `break`, `continue` bulundugu blokta akisi keser; sonraki
  statement'lar uretilmez.
- `if` iki dal da dusmuyorsa akis kesilir. `returns` yalnizca iki dal da
  `return` ise true olur.
- `break`/`continue` yalnizca `loop_depth > 0` iken kabul edilir.
- Fonksiyon govdesi `returns` dondurmezse `MissingReturn` hatasi verilir.
  `while true { ... }` gibi sonsuz donguler su an "dusmuyor" sayilmaz;
  sonunda `return` yoksa derleme reddedilir.
- `for` ve `while` govdesinden sonra dis ortam, dongu sifir veya daha fazla
  kez calismis olabilecegi icin dongu oncesi ortamla birlestirilir. Boylece
  govdede atanan degiskenlerin aralik ve indeks kanitlari disari sizmaz.

## Dal bazli ortam birlestirme

`if` dallari kosula gore daraltilmis ortam kopyalariyla uretilir:

- Iki dal da dusuyorsa, her degisken icin araliklar birlesim (union) alinir;
  `bound_by` yalnizca iki dalda ayniysa korunur.
- Yalnizca bir dal dusuyorsa, o dalin ortami kullanilir.
- Iki dal da dusmuyorsa dongu/if sonrasi ortam degismez.

Bu, `if i < a.len() { ... }` sonrasinda `i` kanitinin kosulsuz kullanilmasini
engeller: else yolu da dusuyorsa kanit birlesimde kaybolur.

## Guard tabanli indeks kaniti

Mevcut `for i in 0..a.len()` kanitina ek olarak su kaliplar kabul edilir:

```rust
if i < a.len() {
    return a[i];
}

if i < a.len() && i >= 0 {
    return a[i];
}
```

Kurallar:

- Kanit yalnizca indeks `Expr::Var(i)`, dizi `Expr::Var(a)` ve karsilastirmanin
  diger tarafi `Expr::Len(a)` oldugunda uretilir.
- `i` ve `a.len()` ayni tam sayi tipinde olmalidir. `for i in 0..a.len()`
  yaziminda baslangic literali `u32`'ye uyarlanir; guard'da tipler acikca
  uyusmalidir.
- Isaretli tiplerde `i >= 0` (veya esdegeri) gerekir. `u32` icin alt sinir
  zaten 0'dir.
- `a` degismez bir baglama (parametre veya `let`) olmalidir. `let mut a`
  uzerinden indeks kaniti uretilmez.
- Kosul daraltma su operatorlerde calisir: `<`, `<=`, `>`, `>=`, `==`, `!=`,
  `&&`, `||`, `!`. Ornekler:
  - `if i >= a.len() { } else { a[i] }` else dalinda kanit vardir.
  - `if !(i < a.len()) { } else { a[i] }` else dalinda kanit vardir.
- Asagidaki kaliplar bilincli olarak kanit uretmez:
  - `i < a.len() - 1`, `i <= a.len() - 1`
  - indeksin `i as u32` gibi bir cast olmasi
  - `a[j]` gibi indeksin baska bir ifade olmasi
  - tam `i32` araliginda `b != 0` ile sifir dislama; aralik iki parcali
    oldugu icin tek aralikla temsil edilemez
- Indeks degiskenine veya diziye atama yapilirsa kanit gecersiz olur. Dongu
  govdesindeki atamalar dongu sonunda dis ortama tasinmaz; birlesim kaniti
  temizler.

## Tip ortami ve literal yazimi

On yuzde `RefCell<HashMap<String, Ty>>` tabanli bir yerel tip ortami vardir.
Blok kapsamlari `lower_block` tarafindan korunur; `if`/`while` govdeleri ve
`for` degiskeni blok disina sizmaz.

- `let x = expr;` ifadesinde tip, ifadeden cikarilir. Cikarilamazsa acik hata
  verilir; tip anotasyonu gerekir.
- Karsilastirma ve aritmetikte bir taraf degisken, diger taraf literalse
  literal diger tarafin tipiyle yazilir. Ornegin `x: u32` icin `x < 10`
  ifadesindeki `10` u32 olur.
- `for i in 0..a.len()` icin once `end` cozulur; literal baslangic `u32`
  olur ve dongu degiskeni `u32` kabul edilir.
- Ayni tip olmayan iki degisken arasindaki islem hala `Mismatch` hatasidir.
  Otomatik genisletme yalnizca literal ve `for` aralik baslangici icin
  vardir.

## Bolme ve mod semantigi

Tam sayi `/` ve `%` icin:

- Bolen araligi yalnizca `0` ise derleme hatasi (`DivisionByZero`).
- Bolen araligi sifiri disliyorsa dogrudan JS `/` veya `%` kullanilir ve
  sonuc tipe gore daraltilir.
- Bolen araligi sifiri icebiliyor ama yalnizca 0 degilse, modul basina bir
  kez `$comet_div` / `$comet_rem` helper'i eklenir. Helper sifir bolende
  `RangeError` firlatir.
- Sonuc her durumda tipin wrapping semantigine gore daraltilir. Ornegin
  `i32::MIN / -1` Rust'ta debug'da panic ederken Comet'te
  `-2147483648` olarak sarilir; `i32::MIN % -1` ise `0` olur.
- `%` isareti bolunenin isaretini izler; JS ve Rust bu noktada aynidir.
- `b != 0` guard'i yalnizca aralik tek parca kalacak sekilde
  daraltilabiliyorsa helper'i eler. Ornegin `u32` icin
  `if b != 0 { a / b }` helper'siz uretilir; tam `i32` icin
  `if b != 0` hala helper kullanir.

Kayan nokta `/` ve `%` dogrudan JS operatorleridir; `f32` sonucu
`Math.fround` ile tutulur.

## Dogrulama

- `cargo test`: 60 test, hepsi gecti.
- `cargo clippy --all-targets -- -D warnings`: temiz.
- `docs/tests/semantics.mjs`: 54 kontrol, hepsi `ok`.
- `docs/examples/demo.rs` on yuzden gecirildiginde uretilen JS, elle kurulmus
  IR demosunun ciktisiyla birebir ayni
  (`frontend::tests::demo_matches_hand_built_ir`).
- Kontrol akisi performans olcumu: `docs/tests/bench-control.mjs`; sonuclar
  `docs/benchmarks/control-flow-baseline.md`.

## Riskler ve sinirlar

- Guard kaniti tek aralikli bir analizdir; iki parcali kumeleri (tam `i32`
  icin `b != 0`) temsil edemez.
- `while`/`for` sonrasi ortam birlestirmesi muhafazakardir; bazi guvenli
  programlarda gereksiz daraltma veya kanit kaybi olabilir.
- `while true` gibi sonsuz donguler `MissingReturn` acisindan "dusmuyor"
  sayilmaz. Bu, kabul edilen programlari kisitlar.
- `break`/`continue` etiketleri, `loop`, `match`, `if let` ve deger ureten
  `if`/`while` yoktur.
- Bolme helper'i sicak yolda ek bir fonksiyon cagrisi ve sifir kontrolu
  getirir. Olcumde helper cagrisi elle yazilmis helper ile paritede; asil
  maliyet sifir kontrolu ve bolme/mod islemi. Bkz.
  `docs/benchmarks/control-flow-baseline.md`. Kanitli sifir-disi bolmelerde
  helper elenir.
- Comet'in tam sayi tasma davranisi Rust'tan farklidir: wrapping'dir.
  Ayni kaynak dosyanin dogrudan `rustc` ile ayni sonucu vermesi beklenmez.
- Struct dizisi hala `Trusted` sinirda sekil dogrulamasi olmadan kullanilir.

## Sonraki adimlar

1. Parametre bazli politika attribute'lari.
2. Struct ileri referanslari ve ic ice struct alanlari.
3. `match`, `loop` ve etiketli `break`/`continue`.
4. `i64/u64` stratejisi ve `u32`'yi sicak yolda int32 bit deseni olarak tutma.
5. Guard kanitini `a.len() - 1`, cast'li indeks ve iki parcali sifir-disi
   araliklar icin genisletme.
