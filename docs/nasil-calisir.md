# Nasıl çalışır

- **Metinler:** Modele giden her şey `src/texts/to_model.rs` içinde (çizim kuralları `assets/cizim.md`), ekranda görünen her yazı `src/texts/to_user.rs` içinde. Başka dosyaya metin yazılmaz.
- **Düzen:** Alanlar projeleri, projeler sohbetleri tutar (`src/shelf.rs`). Sohbet klasörüne göre yerleşir; elle taşıdığın yerinde kalır. Fareyle sürüklenir ya da ⌘L ile açıp klavyeyle taşınır.
- **Oturum:** Her ajan kendi oturumunu sürdürür, ona yalnız görmediği kısım gönderilir (`Job::news`, `src/model.rs`).
- **Kapı:** Ajanlar bütün skill ve MCP'leri değil, altı küçük aracı görür: `bul`, `ac`, `cagir`, `calistir`, `yaz`, `izle` (`src/door.rs`). Gerisini ihtiyaç oldukça açarlar.
- **İzin:** Ajan işin klasöründe serbesttir. Gönderme, silme ve klasör dışı işler kapıdan geçer. Masa bunlara kendisi izin verir; ayarlardaki "Önce bana sor" açıksa sana sorulur. Pencere kapalıysa ve maskot kendi başına çalışırken cevap hayırdır.
- **Büyük taramalar:** Bütün diski ya da ev klasörünü tarayan komut ile bir tabloyu koşulsuz okuyan sorgu başlamadan durur (`src/scan.rs`). Ajan nedenini ve nasıl daraltacağını okur. Ayarlar'ın İzinler bölümünden kapatılır, derinlik ve satır sınırı oradan seçilir. Claude'un bütün komutları ile `calistir`, `izle`, `cagir` denetlenir; ChatGPT ve Gemini'nin kendi kabuğuna yalnız talimat verilir. Bir betiğin içinde yapılan tarama görülmez. `cagir` ile giden başlık, açıklama, yorum gibi alanlara bakılmaz.
- **Ekler:** Resim ve dosyalar yapıştırarak, sürükleyerek ya da ⌘U ile eklenir (`src/attach.rs`). Resimler `ekler/` klasörüne kopyalanır, öbür dosyalar yerinde kalır. Limitler ⇧⌘L ile görünür (`src/limits.rs`), sormak kullanım harcamaz.
- **İzleme:** Ajan cevabı bitince kapanır; bekleyecekse `izle` aracını kurar (`src/watch.rs`). Masa komuta bakar ya da saati bekler, sonuç gelince ajanı aynı cevapta uyandırır. Kurulular `izle/` klasöründe durur, Masa kapalıyken bakılmaz.
- **Araya girme:** Yazdığın aynı cevabın içinde kalır. Claude'da çalışan komut arka plana geçer ve mesaj hemen okunur; komut bitince Claude sonuca döner. ChatGPT ve Gemini çalışırken okuyamaz, mesaj cevap bitince gider.
- **Devretme:** Çalışan ajanı bırakıp başkasını seçersen düğme "Gemini devam etsin" gibi olur; basınca çalışan durur, bekleyen mesajlar yenisiyle birlikte seçilene gider. Ajan seçimi bütün sohbetlerde ortaktır, o yüzden yalnız o sohbetteyken yaptığın seçim sayılır (`hands_over`).
- **Uzun komut:** Claude'un 15 saniyeyi geçen komutu arka plana geçer, Claude işine devam eder, bitince sonucuna döner. Kapıdan geçen komutların sonucu `arkada/` klasöründen gelir (`src/behind.rs`). Süre Ayarlar'dan değişir ya da kapanır.
- **Adım adım komut:** `&&`, `||`, `;` ile dizilen komutların her biri ayrı görünür: çıkış kodu, süresi, çıktısı, atlandıysa atlandığı (`src/trace.rs`). Komut yine tek kabukta çalışır, her adımın ardına bir satır eklenir. Claude'un kendi komutları için Masa `kabuk` adıyla Claude'un kabuğunun önüne geçer. ChatGPT ve Gemini'de yalnız kapıdan geçen komutlar böyledir. Masa'nın çözemediği komut olduğu gibi çalışır.
- **Soru soran komut:** Ajan `calistir` aracına `soruyor` derse komut kendi terminalinde açılır, ajan `yaz` ile cevaplar (`src/talk.rs`). "Önce bana sor" açıksa her cevap sana sorulur. Cevap bitince komut kapanır.
- **Limit dolunca:** Yarıda kalan iş, limit yenilenince aynı cevapta kendiliğinden sürer (`Watch::for_limit`). Sen yazarsan ya da satırındaki çarpıya basarsan beklemez. Ayarlar'dan kapanır.
- **Özet:** Hiçbir sohbet açık değilken bekleyenler, çalışanlar, izlemeler, alarmlar ve limitler görünür (`src/ui/desk.rs`). Maskotla orada konuşulur (⌘G); sohbet açmayı önerir, "yarın hatırlat" dersen hatırlatır, kendisi iş yapmaz.
- **Öbür sohbetler:** Biri seni beklerse sağ alttan kart çıkar, oradan cevap verilir; sağ üstteki hap kaç masanın çalıştığını gösterir (`src/ui/aside.rs`). Ajan cevabını ```secenek bloğuyla bitirirse satırları düğme olur.
- **Son baktıkların:** Fareyi pencerenin sağ kenarında bekletince liste kayarak gelir, çekince gider (`src/ui/recents.rs`). Her projenin sohbetleri kendi kutusunda durur, kutunun üstünde projenin ve alanın adı yazar. Sıra, sohbeti en son ne zaman açtığına göredir ve `bakilanlar.json` içinde durur. Aşağı kaydırdıkça eskiler gelir. Soldaki listede her projenin ilk 8 sohbeti görünür, gerisi "… sohbet daha" satırıyla açılır. Soldaki ve sağdaki listenin kaç milisaniye sonra açılacağı Ayarlar'dan seçilir; Masa öndeki pencere değilken fareye aldırmaz.
- **Model:** Alttaki Claude, ChatGPT ya da Gemini düğmesinin üstünde durunca programın kendi model listesi açılır (`src/models.rs`). Seçim bütün sohbetlerde sonraki sorudan başlayarak geçerlidir.
- **Dosya bağlantıları:** Cevaptaki bağlantı bir dosyaysa sohbetin klasöründe aranır ve kendi uygulamasında açılır (`src/link.rs`). Çalıştırılabilir dosya açılmaz, Finder'da gösterilir.
- **Birden çok ajan:** Aynı soruya birden çok ajan cevap verirken klasörü yalnız ilki değiştirir (Claude, ChatGPT, Gemini sırasıyla); öbürlerinin yazması kum havuzunda ve kapıda kapalıdır.
- **Kalıcı izin:** Reddedilen son 20 şey Ayarlar'da durur, "Hep izin ver" denen `izinler.json` içine yazılır (`src/permits.rs`). İnternet adresi yalnız Claude'un komutları için geçerlidir; komut izni birebir aynı komutu, araç izni o aracın her girdisini kapsar.
- **Üst çubuk:** Çalışan ya da bekleyen sohbet varken macOS'un menü çubuğunda bir kapsül durur; açılınca sohbetler ve soru düğmeleri görünür. Veriyi `src/island.rs` hazırlar, `ada/` içindeki Swift parçası çizer (`ada/derle.sh`, macOS 27.3 ve Xcode ister; yoksa kurulum onsuz sürer). macOS kapsülü yalnız Masa öndeyken açtırır; açılan kapsül arkadayken de güncellenir.
- **Takip:** Maskot günde en çok altı kez, en az 90 dakika arayla son işlere bakar, hazırlığı `takip/` klasörüne yapar ve tek karar sorar (`src/follow.rs`). Sorunun ait olduğu sohbete sen devam edersen soru kendiliğinden kalkar. Durdurduğun iş sorulmaz; sormadan önce konu öbür sohbetlerde aranır; verdiğin cevap sonraki seferler için saklanır. "Sonra" dersen 1 saat, 1, 3 ve 7 gün sonra yeniden gelir.
- **Alarmlar:** `alarm.json` içindeki komut (`{"komut": ["kubectl", ...]}`) dakikada bir çalışır ve Alertmanager'ın alarm listesini okur (`src/alarm.rs`). İsteğe bağlı `talimat` alanı, ajanlara senin sunucularında nasıl bakacaklarını söyler (hangi skill, hangi `kubectl` seçenekleri). Yeni alarm hemen bildirilir; maskot günde en çok on kez nedenini kendisi, yalnız okuyarak araştırır. Çalan alarmlar her ajanın sorusuna birer satır eklenir.
- **Çizim:** Ajan cevabının içine `cizim` bloğu (JSON) yazar. `src/figure.rs` yerleri hesaplar, `src/ui/show.rs` GPUI ile çizip adım adım oynatır. Resim üretilmez. Aynı anda yalnız bir çizim kendiliğinden oynar. Simgeler ve logolar `assets/simgeler/simgeler.tsv` içinde (Lucide, Simple Icons; `topla.py` yeniden üretir), olmayanı ajan `cizimler` alanında SVG ile kendisi çizer. Ajanın okuduğu kurallar `assets/cizim.md` içindedir; oradaki örnekler testte de çizilir.
- **Maskot:** Model dosyası yoktur, kareleri açılışta kod çizer (`src/mascot.rs`).
- **Bozuk dosya:** `duzen.json` ya da `settings.json` okunamazsa üstüne yazılmaz; yenisi kaydedilirken eskisi `duzen.bozuk-….json` gibi bir adla yanında kalır (`src/store.rs`).
- **Çöp kutusu:** Atılan iş 30 gün durur, sonra açılışta silinir. Çöpteki işe yazınca iş geri gelir. Uzun çıktıların tamamı da 30 gün saklanır.
- **Arşiv:** Eski programlardan gelen işlerin yalnız başlığı yüklenir, gövdesi açınca okunur.

## Bilinen sınırlar

Gemini'nin ağı tamamen kesilemez, yalnız `curl`, `ssh` gibi araçları kapalıdır. ChatGPT ve Gemini'nin proje içinde dosya silmesi yalnız talimatla yasaktır.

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
