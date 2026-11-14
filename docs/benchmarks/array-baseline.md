# Dizi ve nesne taban cizgisi

Tarih: 2026-11-14
Betik: `docs/tests/bench-array.mjs`
Baglam: IR'de dizi/nesne destegi yokken "normal JS" bu desenlerde ne kadar hizli,
hangi temsil ne kazandiriyor? Bu olcum 3 numarali isin (typed array / struct)
hedef sayilarini belirler.

## Ortam

- Windows, Node v22.19.0
- Intel i5-1135G7, 4C/8T, baz 2.4 GHz, guc plani "Dengeli"
- Windows Defender real-time koruma kapali (`RealTimeProtectionEnabled: False`)

Defender acikken en iyi sureler yaklasik %20-25 daha yuksekti. Yine de surec
bazinda 1.5-2x oynama kalabiliyor; bu yuzden medyan esas alinir.

## Metodoloji

- `ARRAY_N=10000000`, `ARRAY_N_OBJ=2000000`, `ARRAY_ROUNDS=11`, `ARRAY_REPEAT=5`
- Her vaka ayri Node surecinde, 3 isinma turu, sonra 11 turun en iyisi.
- Tekrarlar vaka bazinda bloklanmaz; her tekrarda tum vakalar karisik sirada
  kosar. Boylece termal/frekans kaymasi tek vakaya yikilmaz.
- Birim: ns / eleman. `medyan/base`, en hizli medyana gore orandir.

## Sonuclar

| vaka | min ns | medyan ns | medyan/base | checksum |
|---|---:|---:|---:|---:|
| u8 sum | 1.240 | 1.315 | 1.00 | 1275000000 |
| gen u8 sum | 1.362 | 1.370 | 1.04 | 1275000000 |
| i32 sum | 5.472 | 5.585 | 4.25 | 122804416 |
| f64 sum | 1.747 | 1.870 | 1.42 | 25000007500000 |
| smi sum (packed Array) | 1.896 | 1.990 | 1.51 | 820029632 |
| u8 scale (store) | 1.338 | 1.418 | 1.08 | 162 |
| soa i32 | 6.118 | 6.338 | 4.82 | 245608832 |
| obj mono | 4.510 | 6.018 | 4.58 | 2045991680 |
| gen obj mono | 5.769 | 6.120 | 4.65 | 2045991680 |
| obj poly (2 shape) | 6.216 | 7.650 | 5.82 | 2045991680 |
| obj mega (5 shape) | 16.092 | 18.182 | 13.83 | 2045991680 |

`gen u8 sum` = `sumU8`, `gen obj mono` = `sumPoints` (uretilen JS).

## Ilk dilim karsilastirmasi

| vaka | elle yazilmis medyan | uretilen medyan | fark |
|---|---:|---:|---:|
| u8 sum | 1.315 | 1.370 | +4.2% |
| obj mono | 6.018 | 6.120 | +1.7% |

Checksum'lar ayni. Farklar tek kosu gurultusunun icinde. Sonuc: uretilen kod,
elle yazilmis monomorfik JS ile parite. `sumU8` sinirda bir `instanceof`
guard'i tasir; dongude guard veya sinir kontrolu yoktur.

## i32 ucurumu

`i32 sum` ve `soa i32` neden `u8`/`f64`'den 4-5x yavas? Bu bir deopt veya
codegen hatasi degil.

Teshis (gecici probe, silindi; sonuc burada kayitli):

- Ayni degerlerle temsil matrisi: u8/i8/u16/i16 ~1.3-1.6 ns, u32/i32 (kucuk
  deger) ~1.7-1.9 ns, i32 tam aralik `|0` ~5.8-6.0 ns, i32 tam aralik float
  biriktirme ~1.9-2.0 ns.
- `--trace-opt --trace-deopt`: iki durumda da TURBOFAN, 0 deopt.
- Optimize assembly: kucuk degerlerde dongu `addl` (int32 toplama) kullanir.
  Tam aralikta `vcvtlsi2sd / vaddsd / vcvttsd2siq` (float64 toplama + geri
  cevirme) uretilir.

Sebep: V8, toplama isleminin feedback'ine gore int32 veya float64 temsili secer.
Tam aralikli i32 verisinde tasma gozlendigi icin float64 yoluna duser. Elle
yazilmis `(s + a[i]) | 0` de ayni davranisi gosterir. Yani uretilen `|0` kodu
normal JS ile paritededir; JS'in kendisi bu desende yavastir.

Bunu "duzeltmek" icin `|0` kaldirilamaz; sarma semantigi degisir. Daha hizli bir
yol ancak toplama araliginin kanitlanmasi veya f64 biriktirmenin guvenli oldugunun
kanitlanmasi ile mumkundur (2^53 hassasiyet siniri unutulmamalidir).

## Yorum

- Typed array ile packed SMI array arasindaki hesaplama farki mutevazi
  (1.3-2.0 ns). Asil kazanc bellekte: u8 eleman 1 bayt, SMI yaklasik 4 bayt.
- Gercek ucurum nesne duzeninde: mono ~6, mega ~18. Struct uretiminin isi
  "elle yazilmis mono nesneden hizli olmak" degil, monomorfizmi garanti etmek
  ve mega/poly'ye dusmeyi engellemek.
- Bu nedenle struct/typed array icin basari kriteri, skalerlerde oldugu gibi,
  elle yazilmis mono JS ile medyan parite olmalidir.

## Tekrarlama

```
cargo run -- dev/out/generated.mjs
node docs/tests/semantics.mjs
$env:ARRAY_REPEAT=5; $env:ARRAY_ROUNDS=11; node docs/tests/bench-array.mjs
```
