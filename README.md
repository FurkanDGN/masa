<div align="center">

<img src="docs/gorseller/simge.png" width="112" alt="Masa simgesi">

# Masa

**Claude, ChatGPT ve Gemini aynı masada. Unuttuklarını hatırlatan bir maskotla.**

Rust ve [GPUI](https://gpui.rs) ile yazılmış, Türkçe bir Mac uygulaması.

[Neden var](#neden-var) · [Ne yapar](#ne-yapar) · [Ne değildir](#ne-değildir) · [Kurulum](#kurulum) · [Nasıl çalışır](docs/nasil-calisir.md)

</div>

![Özet ekranı: maskotun sorusu, bekleyen, çalışan ve izlenen işler, limitler](docs/gorseller/ozet.webp)

## Neden var

Üç yapay zekâ kullanıyorsan üç ayrı penceren var. Birine anlattığını öbürü bilmiyor. Biri çalışırken başka işe geçiyorsun, döndüğünde hangisi bitmişti, hangisi sana soru sormuştu, hatırlamıyorsun.

Masa bu dağınıklıktan doğdu. Aynı anda çok iş açan ve yarısını unutan biri için yapıldı:

| Dert | Masa ne yapıyor |
| --- | --- |
| Her ajan ayrı pencerede | Üçü de aynı sohbette, aynı klasörde çalışır |
| Birine anlattığını öbürüne yeniden anlatmak | Sohbete sonradan giren ajan, konuşulanları alır |
| Biten ve seni bekleyen işi unutmak | Maskot takip eder, tek soruyla önüne getirir |
| Uzun cevabı okuyamamak | Ajan anlatacağını yazıyla değil, hareketli çizimle gösterir |
| "Limitim ne kadar kaldı?" | Üç aboneliğin limiti tek ekranda |
| Limit dolunca yarıda kalan iş | Limit yenilenince kendiliğinden sürer |
| Ajan bir komutu beklerken seni duymaz | Uzun komut arka plana geçer, sohbet sürer |

## Ne yapar

### Üçüne birden sor

Birden çok ajan seç, nasıl çalışacaklarına göndermeden karar ver: biri işi yapıp öbürü denetlesin ya da her biri ayrı cevaplasın. Masa ne olacağını sen göndermeden önce yazar. Klasörü yalnız biri değiştirir, böylece birbirlerinin işini bozmazlar.

![Aynı soruya Claude, ChatGPT ve Gemini'nin yan yana cevabı](docs/gorseller/uclu.webp)

### Okumak yerine gör

Ajan karışık bir şeyi anlatırken çizer: kutular yanar, oklarda noktalar akar, sayılar büyür. Bunlar resim değil; Masa canlı çizer, sen adım adım ileri geri gidersin.

![Bir siparişin neden yavaş olduğunu adım adım anlatan hareketli çizim](docs/gorseller/cizim.gif)

### Tek tıkla karar ver

Ajanın ne okuduğunu, hangi komutu çalıştırdığını cevabın içinde görürsün. Karar sana kaldığında seçenekler düğme olur. O sırada başka sohbetteysen soru sağ alttan kart olarak gelir.

![Ajanın yaptığı adımlar, çizim ve cevap düğmeleri](docs/gorseller/sohbet.webp)

### Komutun nerede takıldığını gör

Ajan beş komutu arka arkaya çalıştırınca tek bir yığın yazı görmezsin. Her adımın sonucu, süresi ve çıktısı ayrı durur; hata veren adım kırmızıdır. Komut sürerken son yazdığı satır altında akar; Claude, ChatGPT ve Gemini'de aynıdır.

![Beş adımlı bir komut: dördü geçmiş, yayına alma adımı hata vermiş](docs/gorseller/adimlar.webp)

### Unuttuğunu maskot hatırlasın

Son işlerine bakar, yarım kalanı bulur, hazırlığını yapar ve sana tek bir karar sorar. "Sonra" dersen sonra yine gelir. "Yarın hatırlat" yazman da yeter. Sürekli dürtmez: günde en çok altı kez kendiliğinden bakar.

### Bekleme işini ajana bırak

"Testler bitince haber ver" ya da "her sabah yedeğe bak" de. Ajan izlemeyi kurar ve kapanır; sonuç gelince Masa onu aynı sohbette uyandırır. Masa kapalıyken bakılmaz, açılınca kaldığı yerden sürer.

Limit dolarsa da beklemek sana kalmaz: yarıda kalan iş, limit yenilenince aynı cevapta devam eder.

### İşlerini ayır

<img src="docs/gorseller/liste.webp" width="280" align="right" alt="Alanlar, projeler ve sohbetlerin durduğu yan liste">

- İş ve kişisel projeler ayrı alanlarda durur.
- Sohbet, klasörüne göre kendi projesine yerleşir; istersen sürükleyip taşırsın.
- Önemli olanı iğnele, sıralamayı değiştir.
- Sohbetin başlığını ajan koyar, istersen değiştirirsin.
- Attığın sohbet çöpte 30 gün bekler.
- Her şeyin klavye kısayolu var. ⌘'ye iki kez bas, hepsi ekrana gelsin.

<br clear="right">

### Kaldığın yere dön

<img src="docs/gorseller/son-baktiklarin.webp" width="300" align="right" alt="Son bakılan sohbetler, projelerine göre kutularda">

Fareyi pencerenin sağ kenarına götür, son baktığın sohbetler açılsın. Her proje kendi kutusunda durur, üstünde iş mi kişisel mi olduğu yazar. Hangi sohbette olduğun işaretlidir.

Listelerin ne kadar bekleyince açılacağını Ayarlar'dan seçersin. Satıra sığmayan ismin üstünde durursan tamamı görünür.

<br clear="right">

### Masa'ya geçmeden cevapla

Çalışan ve seni bekleyen işler macOS'un üst çubuğundaki kapsülde durur. Aç, kimin ne yaptığını gör, ajanın sorusunu oradan cevapla. macOS 27.3 ister.

![Üst çubuktaki kapsül: solda çalışan işler, sağda ajanın sorusu ve cevap düğmeleri](docs/gorseller/kapsul.webp)

### Ayrıca

- **Araya girme:** Ajan çalışırken yazabilirsin. Claude ve Gemini mesajını hemen okur, çalışan komut arkada sürer; ChatGPT cevabı bitince okur.
- **Devretme:** Biri çalışırken başka ajanı seçip yaz. Çalışan durur, seçtiğin konuşmayı okuyup devam eder.
- **Uzun komut:** Claude'un 15 saniyeyi geçen komutu arka plana geçer. Süreyi değiştirebilir ya da kapatabilirsin.
- **Soru soran komut:** Kurulum gibi soru soran komutları ajan kendisi cevaplar.
- **Büyük tarama engeli:** Bütün diski ya da bütün bir tabloyu okuyacak komut başlamadan durur. Sınırı Ayarlar'dan seçersin.
- **Skill ve MCP:** Hepsi üç ajana da açıktır. Ajan baştan hepsini yüklenmez, gerekeni arayıp açar.
- **Konuşma biçimi:** Seninle nasıl konuşulacağını `~/Library/Application Support/masa/konusma.md` dosyasına yaz; üç ajana da her mesajda hatırlatılır. Her işte geçerli kurallarını aynı yerdeki `kurallar.md` dosyasına yaz.
- **Kendi bekçin:** Claude Code'da komutlardan önce çalışan denetim programını `bekci` adıyla aynı klasöre koy; üç ajanın komutlarını da denetler.
- **Ortak hafıza:** Notların [Beyin](https://github.com/avenoxai/avenoxbeyin)'den gelir, üç ajan da aynı notları görür.
- **Sunucu alarmları:** Alertmanager'daki alarmı haber verir, nedenini yalnız okuyarak araştırır.
- **Ekler:** Resim ve dosyayı yapıştır, sürükle ya da ⌘U ile ekle.

## Ne değildir

- **Yeni bir yapay zekâ değil.** Cevapları `claude`, `codex` ve `agy` programları verir.
- **API anahtarıyla çalışmaz.** Zaten ödediğin abonelikleri kullanır; limitlerin de onlarındır.
- **Kod düzenleyici değil.** Dosyaları ajan değiştirir, sen kendi düzenleyicinde açarsın.
- **Bir bulut hizmeti değil.** Sohbetler senin Mac'inde durur. Sorduğun şey, seçtiğin ajanın kendi şirketine gider.
- **Windows ve Linux'ta çalışmaz.** Arayüzü de yalnız Türkçe.

> [!IMPORTANT]
> Ajanlar varsayılan ayarda klasör dışına çıkarken, bir şey gönderirken ya da silerken **sana sormaz**. Sorsun istiyorsan Ayarlar'dan (⌘,) "Önce bana sor"u aç.

## Kurulum

Gerekenler: macOS 13 ya da yenisi, [Rust](https://rustup.rs), Xcode ve şu programlardan en az biri, girişi yapılmış hâlde:

| Ajan | Program |
| --- | --- |
| Claude | `claude` |
| ChatGPT | `codex` (ChatGPT uygulamasının içinde gelir) |
| Gemini | `agy` |

```sh
git clone https://github.com/FurkanDGN/masa.git
cd masa
./kur.sh
```

Masa'yı derler, `~/Applications/Masa.app` olarak kurar ve Mac açılınca başlatır. `/Applications`'a taşırsan sonraki kurulum orayı günceller. Programlardan biri yoksa öbürleri çalışmaya devam eder.

**İlk beş dakika:** ⌘N ile yeni iş aç, ⌘O ile klasörünü seç, alttan ajanını seç, yaz ve Enter'a bas. Ne yapacağını unutursan ⌘G.

## Geliştirme

```sh
cargo test
MASA_HOME=~/masa-deneme cargo run
```

`MASA_HOME`, kurulu Masa açıkken denemeyi ayrı klasörde tutar. İçerisi nasıl kurulu, hangi dosya ne yapar: [docs/nasil-calisir.md](docs/nasil-calisir.md).

<sub>Ekran görüntüleri uygulamanın kendisinden, uydurma örnek verilerle çekildi. Simgeler: <a href="https://lucide.dev">Lucide</a> ve <a href="https://simpleicons.org">Simple Icons</a>.</sub>
