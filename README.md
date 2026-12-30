# Masa

Claude, ChatGPT ve Gemini'yi tek pencerede, aynı işin üstünde çalıştıran Mac uygulaması. Rust ve [GPUI](https://gpui.rs) ile yazıldı.

## Kurulum

```sh
./kur.sh
```

Derler, `~/Applications/Masa.app` olarak kurar ve Mac açılınca başlatır. Geliştirirken `cargo run` yeter; kurulu Masa açıksa ayrı klasör ister: `MASA_HOME=~/masa-deneme cargo run`.

Cevapları `claude`, `codex` (ChatGPT uygulamasının içinde) ve `agy` programları verir; Masa onları arkada, kendi aboneliklerinle çalıştırır. API anahtarı yoktur. Programlardan biri yoksa öbürleri çalışmaya devam eder.

Ortak notlar [Beyin](https://github.com/avenoxai/avenoxbeyin)'den gelir. Kuruluysa kendisi seçilir; değilse Ayarlar'daki "Kur" son resmi sürümü doğrulayıp `~/Beynim`'e kurar (Python 3.11+ ister).

## Kısayollar

⌘'ye arka arkaya iki kez bas, hepsi ekrana gelir. Liste `src/texts/to_user.rs` içindeki `SHORTCUTS`'tan çizilir.

## Nasıl çalışır

- **Metinler:** Modele giden her şey `src/texts/to_model.rs` içinde (çizim kuralları `assets/cizim.md`), ekranda görünen her yazı `src/texts/to_user.rs` içinde. Başka dosyaya metin yazılmaz.
- **Düzen:** Alanlar projeleri, projeler sohbetleri tutar (`src/shelf.rs`). Sohbet klasörüne göre yerleşir; elle taşıdığın yerinde kalır. Fareyle sürüklenir ya da ⌘L ile açıp klavyeyle taşınır.
- **Oturum:** Her ajan kendi oturumunu sürdürür, ona yalnız görmediği kısım gönderilir (`Job::news`, `src/model.rs`).
- **Kapı:** Ajanlar bütün skill ve MCP'leri değil, beş küçük aracı görür: `bul`, `ac`, `cagir`, `calistir`, `izle` (`src/door.rs`). Gerisini ihtiyaç oldukça açarlar.
- **İzin:** Ajan işin klasöründe serbesttir. Gönderme, silme ve klasör dışı işler kapıdan geçer. Masa bunlara kendisi izin verir; ayarlardaki "Önce bana sor" açıksa sana sorulur. Pencere kapalıysa ve maskot kendi başına çalışırken cevap hayırdır.
- **Ekler:** Resim ve dosyalar yapıştırarak, sürükleyerek ya da ⌘U ile eklenir (`src/attach.rs`). Resimler `ekler/` klasörüne kopyalanır, öbür dosyalar yerinde kalır. Limitler ⇧⌘L ile görünür (`src/limits.rs`), sormak kullanım harcamaz.
- **İzleme:** Ajan cevabı bitince kapanır; bekleyecekse `izle` aracını kurar (`src/watch.rs`). Masa komuta bakar ya da saati bekler, sonuç gelince ajanı aynı cevapta uyandırır. Kurulular `izle/` klasöründe durur, Masa kapalıyken bakılmaz.
- **Araya girme:** Yazdığın aynı cevabın içinde kalır. Claude'da çalışan komut arka plana geçer ve mesaj hemen okunur; komut bitince Claude sonuca döner. ChatGPT ve Gemini çalışırken okuyamaz, mesaj cevap bitince gider.
- **Özet:** Hiçbir sohbet açık değilken bekleyenler, çalışanlar, izlemeler, alarmlar ve limitler görünür (`src/ui/desk.rs`). Maskotla orada konuşulur (⌘G); sohbet açmayı önerir, "yarın hatırlat" dersen hatırlatır, kendisi iş yapmaz.
- **Öbür sohbetler:** Biri seni beklerse sağ alttan kart çıkar, oradan cevap verilir; sağ üstteki hap kaç masanın çalıştığını gösterir (`src/ui/aside.rs`). Ajan cevabını ```secenek bloğuyla bitirirse satırları düğme olur.
- **Model:** Alttaki Claude, ChatGPT ya da Gemini düğmesinin üstünde durunca programın kendi model listesi açılır (`src/models.rs`). Seçim bütün sohbetlerde sonraki sorudan başlayarak geçerlidir.
- **Dosya bağlantıları:** Cevaptaki bağlantı bir dosyaysa sohbetin klasöründe aranır ve kendi uygulamasında açılır (`src/link.rs`). Çalıştırılabilir dosya açılmaz, Finder'da gösterilir.
- **Birden çok ajan:** Aynı soruya birden çok ajan cevap verirken klasörü yalnız ilki değiştirir (Claude, ChatGPT, Gemini sırasıyla); öbürlerinin yazması kum havuzunda ve kapıda kapalıdır.
- **Kalıcı izin:** Reddedilen son 20 şey Ayarlar'da durur, "Hep izin ver" denen `izinler.json` içine yazılır (`src/permits.rs`). İnternet adresi yalnız Claude'un komutları için geçerlidir; komut izni birebir aynı komutu, araç izni o aracın her girdisini kapsar.
- **Üst çubuk:** Çalışan ya da bekleyen sohbet varken macOS'un menü çubuğunda bir kapsül durur; açılınca sohbetler ve soru düğmeleri görünür. Veriyi `src/island.rs` hazırlar, `ada/` içindeki Swift parçası çizer (`ada/derle.sh`, macOS 27.3 ve Xcode ister; yoksa kurulum onsuz sürer). macOS kapsülü yalnız Masa öndeyken açtırır; açılan kapsül arkadayken de güncellenir.
- **Takip:** Maskot günde en çok altı kez, en az 90 dakika arayla son işlere bakar, hazırlığı `takip/` klasörüne yapar ve tek karar sorar (`src/follow.rs`). Sorunun ait olduğu sohbete sen devam edersen soru kendiliğinden kalkar. "Sonra" dersen 1 saat, 1, 3 ve 7 gün sonra yeniden gelir.
- **Alarmlar:** `alarm.json` içindeki komut (`{"komut": ["kubectl", ...]}`) dakikada bir çalışır ve Alertmanager'ın alarm listesini okur (`src/alarm.rs`). İsteğe bağlı `talimat` alanı, ajanlara senin sunucularında nasıl bakacaklarını söyler (hangi skill, hangi `kubectl` seçenekleri). Yeni alarm hemen bildirilir; maskot günde en çok on kez nedenini kendisi, yalnız okuyarak araştırır. Çalan alarmlar her ajanın sorusuna birer satır eklenir.
- **Çizim:** Ajan cevabının içine `cizim` bloğu (JSON) yazar. `src/figure.rs` yerleri hesaplar, `src/ui/show.rs` GPUI ile çizip adım adım oynatır. Resim üretilmez. Aynı anda yalnız bir çizim kendiliğinden oynar. Simgeler ve logolar `assets/simgeler/simgeler.tsv` içinde (Lucide, Simple Icons; `topla.py` yeniden üretir), olmayanı ajan `cizimler` alanında SVG ile kendisi çizer. Ajanın okuduğu kurallar `assets/cizim.md` içindedir; oradaki örnekler testte de çizilir.
- **Maskot:** Model dosyası yoktur, kareleri açılışta kod çizer (`src/mascot.rs`).
- **Çöp kutusu:** Atılan iş 30 gün durur, sonra açılışta silinir. Çöpteki işe yazınca iş geri gelir. Uzun çıktıların tamamı da 30 gün saklanır.
- **Arşiv:** Eski programlardan gelen işlerin yalnız başlığı yüklenir, gövdesi açınca okunur.

Bilinen sınırlar: Gemini'nin ağı tamamen kesilemez, yalnız `curl`, `ssh` gibi araçları kapalıdır. ChatGPT ve Gemini'nin proje içinde dosya silmesi yalnız talimatla yasaktır.

## Dosyalar

`~/Library/Application Support/masa` altında; `MASA_HOME` yeri değiştirir.

| Yer | İçinde |
| --- | --- |
| `jobs/`, `arsiv/`, `arsiv.json` | İşler, eski işler, eski işlerin listesi |
| `duzen.json` | Alanlar, projeler ve elle taşınan sohbetler |
| `skills/`, `kurallar.md` | Bütün ajanların kullandığı skill'ler ve kurallar |
| `mcp.json`, `girisler.json` | MCP sunucuları ve girişleri (yalnız sen okuyabilirsin) |
| `araclar.json` | MCP araçlarının listesi; `masa araclar` yeniler |
| `takip.json`, `alarmlar.json` | Maskotun soruları, son görülen alarmlar |
| `cizimler/` | Eski sohbetlerin resimleri |

## Deneme

```sh
cargo test
```

Gerçek pencereyi ekranı meşgul etmeden sürmek için `driver` özelliği vardır; komutlar [gpui-kit belgesinde](https://gpui-kit.com). Geliştirme derlemesinde `MASA_TEST_AGENTS`, ajan programlarının aranacağı klasördür.
