# Kontrol akisi taban cizgisi

Tarih: 2026-11-17
Betik: `docs/tests/bench-control.mjs`
Baglam: `0003` kontrol akisi diliminin urettigi JS'te sinir guard'i, dongu
dallanmasi, div/mod helper'i ve mantiksal ifade maliyetini olcmek.

## Ortam

- Windows, Node v22.19.0
- Intel Core i5-1135G7, 4C/8T, 2.4 GHz, guc plani "Dengeli"
- Windows Defender real-time koruma acik (`DisableRealtimeMonitoring: False`)

Defender acik oldugu icin mutlak ns degerleri, Defender kapaliyken alinan
`array-baseline.md` ile dogrudan kiyaslanmamalidir. Ayni kosudaki oranlar ve
varyantlar arasi farklar anlamlidir.

## Metodoloji

- `CONTROL_N=5000000`, `CONTROL_ROUNDS=7`, `CONTROL_REPEAT=3`,
  `CONTROL_WARM=300000`
- Her (vaka, varyant) cifti ayri Node surecinde olculur; JIT feedback
  varyantlar arasinda paylasilmaz.
- Her surecte 3 isinma turu, sonra 7 turun en iyisi alinir. Uc ayri surec
  tekrari yapilir ve surec sonuclarinin medyani raporlanir.
- Tekrarlar vaka bazinda bloklanmaz; her tekrarda tum satirlar karisik sirada
  kosar. Boylece termal/frekans kaymasi tek bir vakaya yikilmaz.
- Birim: ns / cagri.
- `checksum` her varyantta ayni olmalidir; farkli cikarsa satirlar
  kiyaslanmaz.

Varyantlar:

- `generated`: derleyicinin `demo.rs` icin urettigi JS.
- `hand+guards`: ayni sinir guard'lari ve ayni kontrol akisi elle yazilmis JS.
- `hand helper`: div/mod icin ayni helper fonksiyonlari elle yazilmis JS.
- `hand direct`: `between` icin `x >= lo && x <= hi` bicimi, guard'siz.
- `hand naive`: sinir guard'lari olmayan duz JS. Gecersiz girdilerde semantik
  farklidir; olcum yalnizca gecerli girdi araliginda yapilir.

## Sonuclar

| vaka | varyant | min ns | medyan ns | medyan/naive |
|---|---|---:|---:|---:|
| readU8 in-bounds | generated | 2.703 | 2.770 | 2.42x |
| readU8 in-bounds | hand+guards | 2.692 | 2.710 | 2.36x |
| readU8 in-bounds | hand naive | 1.115 | 1.147 | 1.00x |
| readU8 out-of-bounds | generated | 2.727 | 2.749 | - |
| readU8 out-of-bounds | hand+guards | 2.703 | 2.727 | - |
| skipFive | generated | 6.478 | 6.587 | 0.98x |
| skipFive | hand+guards | 6.487 | 6.697 | 1.00x |
| skipFive | hand naive | 6.672 | 6.706 | 1.00x |
| divRem | generated | 5.832 | 5.998 | 1.42x |
| divRem | hand helper | 5.800 | 5.810 | 1.38x |
| divRem | hand+guards | 5.863 | 5.872 | 1.39x |
| divRem | hand naive | 4.164 | 4.222 | 1.00x |
| between | generated | 2.017 | 2.081 | 1.66x |
| between | hand+guards | 2.062 | 2.252 | 1.80x |
| between | hand direct | 1.241 | 1.248 | 1.00x |
| between | hand naive | 1.241 | 1.253 | 1.00x |

Tum vakalarda `checksum: ayni`.

`--trace-opt --trace-deopt` kontrolu, generated varyantlarda 0 deopt gosterdi:
`readU8` iki vakada 2, `skipFive` 2, `divRem` 4, `between` 2 optimizing
kaydi uretti.

## Yorum

- `readU8` ic ve dis indeks vakalarinda generated, elle yazilmis guard'li JS
  ile paritede. Kanitli indeks erisimi derleme tarafinda ek bir daraltma veya
  kontrol uretmiyor.
- `readU8 in-bounds` farki codegen degil, cagri basina calisan
  `instanceof` + `u32` + sinir kontroludur: generated 2.42x, hand+guards 2.36x.
  Kucuk fonksiyonlarda bu maliyet gorunur; sicak dongude her eleman icin
  disa aktarilan fonksiyon cagrilmamalidir.
- `skipFive` generated, guard'siz elle yazilmis dongu ile ayni veya biraz
  daha hizli. `while` + `continue` + `break` codegen'i JIT dostu; sinir guard'i
  cagri basina bir kez calisiyor.
- `divRem` generated, ayni helper'lari elle yazan varyantla paritede
  (yaklasik %3 fark, gurultu icinde). Asil maliyet helper cagrisi degil,
  sifir kontrolu ve tam sayi bolme/mod isleminin kendisi: naive'e gore 1.42x.
  Helper'i elemek icin sifir disi kanit gerekir; sadece helper'i inline etmek
  bu farki kapatmaz.
- `between` generated, guard'li elle yazilmis varyantla paritede. Guard'siz
  `x >= lo && x <= hi` ile `!((x < lo) || (x > hi))` arasinda olculebilir fark
  yok. Fark yine sinir guard'larindan geliyor: yaklasik 0.8 ns / cagri.
- Genel olarak uretilen kod, elle yazilmis esdegeriyle paritede. Kontrol
  akisi diliminde codegen kaynakli bir JIT sorunu gorulmedi.

## Karar baglami

Bu olcum, kontrol akisi diliminde codegen bicimini optimize etmeyi ilk is
yapmamak gerektigini gosteriyor. Olculebilir maliyet sinir guard'lari ve
sifir kontrolu. Bu nedenle sonraki dilim icin en yuksek getirili adaylar:

1. Parametre bazli politika attribute'lari: guard'i parametre bazinda kapatma.
2. Checked/unchecked ic fonksiyon ayrimi: sicak yolda sinir guard'ini bir kez
   odeme.
3. Sifir disi kanitlanan bolmelerde helper'in elenmesi ve bunun daha genis
   araliklara tasinmasi.

## Sinirlar

- Defender acik, sabit frekans yok; yuzde 10 altindaki farklar tek basina
  karar nedeni sayilmamali.
- Olcum tek bir CPU ve Node surumu ile sinirli.
- `hand naive` semantik olarak guvenli degildir; yalnizca guard maliyetinin
  kiyaslama tabanidir.

## Tekrarlama

```
cargo run -- docs/examples/demo.rs dev/out/generated.mjs
node docs/tests/semantics.mjs
node docs/tests/bench-control.mjs
```

Daha uzun kosu:

```
$env:CONTROL_N=20000000; $env:CONTROL_ROUNDS=9; $env:CONTROL_REPEAT=5
node docs/tests/bench-control.mjs
```

Trace ile tek vaka:

```
$env:CONTROL_CASE='readU8 in-bounds'; $env:CONTROL_VARIANT='generated'
node --trace-opt --trace-deopt docs/tests/bench-control.mjs
```
