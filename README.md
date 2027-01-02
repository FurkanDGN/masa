<div align="center">

<img src="docs/gorseller/simge.png" width="112" alt="Masa simgesi">

# Masa

Claude, ChatGPT ve Gemini'yi aynı sohbette kullanan Mac uygulaması

</div>

![Ana ekran](docs/gorseller/ozet.webp)

Kurulu `claude`, `codex` ve `agy` programlarını kullanır. API anahtarı istemez, mevcut aboneliklerinle çalışır. Rust ve [GPUI](https://gpui.rs) ile yazıldı. Arayüz dili Türkçe.

## Kurulum

Gerekenler:

- macOS 13 veya üstü
- [Rust](https://rustup.rs) ve Xcode
- Giriş yapılmış en az bir ajan: `claude`, `codex` veya `agy`

```sh
git clone https://github.com/FurkanDGN/masa.git
cd masa
./kur.sh
```

Uygulama `~/Applications/Masa.app` olarak kurulur ve oturum açılınca başlar.

> [!IMPORTANT]
> Ajanlar varsayılan ayarda klasör dışına yazar, dosya siler ve veri gönderir. Önce onay istemeleri için **Ayarlar > İzinler > İzin iste** seçeneğini aç.

## Özellikler

### Birden çok ajan

Mesaj kutusundaki düğmeden cevaplayan ajan, modeli ve effort seviyesi seçilir. İkinci bir ajan eklenirse iki seçenek vardır:

| Seçenek | Ne yapar |
| --- | --- |
| Kontrol etsin | Cevabı kontrol eder |
| O da cevaplasın | Aynı anda kendi cevabını yazar |

Dosyaları yalnızca **cevaplayan** ajan değiştirir. Cevaplar sonradan tek cevapta birleştirilebilir.

![Üç ajanın cevabı](docs/gorseller/uclu.webp)

### Komutlar

- Art arda çalışan komutların sonucu, süresi ve çıktısı ayrı ayrı görünür.
- Uzun komutlar arka plana alınır. Süre ayarlardan değişir.
- Diskin veya bir tablonun tamamını okuyan komutlar engellenir. Sınır ayarlardan değişir.

![Adım adım komut çıktısı](docs/gorseller/adimlar.webp)

### Çizimler

Ajanlar akış, grafik, karşılaştırma ve zaman çizelgesi çizebilir. Çizimler adım adım oynatılır.

![Hareketli çizim](docs/gorseller/cizim.gif)

### Çalışırken mesaj gönderme

- Claude ve Gemini mesajı çalışırken okur, ChatGPT cevabı bitince.
- Başka bir ajan seçip yazarsan çalışan durur, yeni ajan sohbete devam eder.
- Limit dolarsa sohbet, limit yenilenince devam eder.
- Masa kapanıp açılınca son ekran geri gelir, yarım kalan işler devam eder.
- "Alt ajan kullan" yazarsan ajan işi bölüp en fazla altı ajana verir, cevapları toplar.
- **Swarm** 2–8 ajanı aynı hedefte çalıştırır. Görevleri bölüşür, panoda konuşurlar; panoya sen de yazarsın.

### Sohbet listesi

<img src="docs/gorseller/liste.webp" width="280" align="right" alt="Sohbet listesi">

- Sohbetler klasörüne göre projelere ayrılır, projeler alanlara.
- Sabitleme, taşıma ve yeniden adlandırma satırdaki **⋯** menüsündedir.
- Silinenler çöp kutusunda 30 gün saklanır.
- **Ara** (⌘F) başlıklarda ve mesajlarda arar.
- **Son sohbetler** sağ üsttedir.
- Sağ üstteki **Böl** (⌘E) ekranı ikiye ayırır: bir yanda iş, bir yanda kişisel sohbetler. Her yarının mesaj kutusu ayrıdır.
- Kısayolların listesi için ⌘ tuşuna iki kez bas.

<br clear="right">

### Hatırlatma ve izleme

- Maskot yarım kalan işleri bulur ve sorar. Günde en fazla altı kez kendiliğinden bakar.
- "Yarın hatırlat" yazarak hatırlatma eklenir.
- "Testler bitince haber ver" veya "her sabah yedeğe bak" gibi istekler izlemeye alınır. Masa açık olmalıdır.
- Alertmanager alarmları bildirilir.

### Menü çubuğu

Çalışan ve okunmamış sohbetler menü çubuğunda görünür. Ajanın sorusu oradan cevaplanabilir. macOS 27.3 gerekir.

![Menü çubuğu](docs/gorseller/kapsul.webp)

### Skill, MCP ve notlar

- Skill'ler ve MCP sunucuları üç ajanda da çalışır.
- [Beyin](https://github.com/avenoxai/avenoxbeyin) notları mesajla birlikte gönderilir.

`~/Library/Application Support/masa` klasöründeki dosyalar:

| Dosya | İçerik |
| --- | --- |
| `konusma.md` | Her mesajda ajana gönderilen konuşma kuralları |
| `kurallar.md` | Tüm sohbetlerde geçerli kurallar |
| `bekci` | Komutlardan önce çalışan denetim programı (Claude Code hook biçimi) |

## Gizlilik

Sohbetler bu Mac'te saklanır. Mesajlar seçtiğin ajanın şirketine gönderilir.

## Geliştirme

```sh
cargo test
MASA_HOME=~/masa-deneme cargo run
```

Kodun yapısı: [docs/nasil-calisir.md](docs/nasil-calisir.md)

<sub>Ekran görüntülerinde örnek veriler var. Simgeler: <a href="https://lucide.dev">Lucide</a>, <a href="https://simpleicons.org">Simple Icons</a>.</sub>
