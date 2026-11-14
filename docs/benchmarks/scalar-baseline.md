# Skaler taban cizgisi

Tarih: 2026-11-14 10:31
Betik: `docs/tests/bench.mjs`
Kaynak log: `dev/scripts/last-jscheck.log`
Node: v22.19.0

Not: Bu kosu, Defender real-time koruma kapatilmadan once alindi. Dizi
benchmark'inda Defender'in en iyi sureleri yaklasik %20-25 sisirdigi goruldu;
asagidaki mutlak ns degerleri ayni kosullarda tekrar kosulmadan kiyaslanmamali.
Oranlar ve "uretilen vs elle yazilmis guard'li" karsilastirmasi gecerlidir.

## Metodoloji

`bench.mjs`, her (vaka, varyant) ciftini ayri Node surecinde olcer. Isinma
sonrasi 7 turun en iyisi alinir, 3 ayri surecte tekrarlanip en iyisi raporlanir.
Birim: ns / cagri (dongu vakalarinda ns / ic iterasyon).

Varyantlar:

- `generated`: derleyicinin urettigi kod, guard'lar dahil.
- `hand+guards`: ayni semantigin elle yazilmis hali.
- `hand naive`: guard'siz duz JS, sinir maliyetinin ust siniri.

## Sonuclar

| vaka | generated | hand+guards | hand naive | generated / naive |
|---|---:|---:|---:|---:|
| addU8 | 3.073 | 2.895 | 1.368 | 2.25x |
| dbl | 3.852 | 3.968 | 2.532 | 1.52x |
| mulWrap | 5.382 | 5.530 | 5.270 | 1.02x |
| loopSum k=1 | 2.837 | 2.938 | 3.164 | 0.90x |
| loopSum k=10 | 1.048 | 0.966 | 1.173 | 0.89x |
| loopSum k=100 | 1.246 | 1.158 | 1.296 | 0.96x |
| loopSum k=1000 | 1.124 | 1.155 | 1.148 | 0.98x |

Tum vakalarda `checksum: ayni`. `--trace-opt --trace-deopt` ile 0 bailout;
`addU8`, `dbl`, `mulWrap`, `loopSum`, `step` TurboFan'a cikti.

## Yorum

- Uretilen kod, elle yazilmis guard'li JS ile paritede: `addU8`'de %6 yavas,
  `dbl` ve `mulWrap`'ta %3 hizli.
- `addU8` ve `dbl`'nin naive JS'e gore 2.25x / 1.52x yavas olmasinin sebebi
  codegen degil, cagri basina calisan Strict sinir dogrulamasidir. Naive
  varyantta bu dogrulama hic yok.
- `loopSum` sicak yolu, naive JS ile basabas veya daha hizli (0.89x - 0.98x).
  Sinir guard'i dongu basina bir kez calisir; k buyudukce maliyet yayilir.
- `mulWrap` pratikte esit (1.02x): Wrap daraltmasi `|0` + `Math.imul` ile
  naive `Math.imul` arasinda olculebilir fark yok.

## Karar baglami

Skalerlerde "normal JS'den kaybetmemek" hedefi sicak yolda saglandi. Sinir
fonksiyonlarinda kalan fark, Strict/Wrap dogrulamasinin kendisidir ve kodgenle
kapatilamaz. Iki secenek degerlendirildi:

1. Checked + unchecked cifti: guard'i cagri basina degil, sinirda bir kez
   calistirir. Mevcut bench sayilarini degistirmez; `CallToExported` kisitini
   kaldirir.
2. Dizi/nesne temsilleri: gercek is yuklerinde belirleyici. Ilk dilim olarak
   uygulandi, bkz. `docs/decisions/0001-typed-array-struct-slice.md` ve
   `docs/benchmarks/array-baseline.md`.

## Tekrarlama

```
cargo run -- dev/out/generated.mjs
node docs/tests/bench.mjs
```

Kucuk farklar (yuzde 10 alti) icin sabit frekans ve daha fazla tekrar gerekir;
ayrintilar `docs/README.md` icindeki olcum ilkelerinde.
