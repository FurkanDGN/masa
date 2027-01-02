# Kodun yapısı

Masa tek bir Rust programıdır. Aynı program pencere, ajanlara verilen MCP sunucusu (`masa kapi`) ve ajan kabuğu (`kabuk`) olarak çalışır.

## Arayüz

| Dosya | İçerik |
| --- | --- |
| `src/ui/mod.rs` | Uygulama durumu, mesaj gönderme, kısayollar |
| `src/ui/view.rs` | Ana pencere |
| `src/ui/desk.rs` | Ana ekran ve maskotla konuşma |
| `src/ui/list.rs` | Sol taraftaki sohbet listesi |
| `src/ui/recents.rs` | Son sohbetler |
| `src/ui/screen.rs` | Açılışta son ekran ve yarım kalan işler |
| `src/ui/aside.rs` | Bildirim kartları, çalışan sohbetler menüsü |
| `src/ui/settings.rs` | Ayarlar |
| `src/ui/show.rs`, `src/figure.rs` | Çizimler |
| `src/island.rs`, `ada/` | Menü çubuğu (Swift, macOS 27.3) |
| `src/texts/to_user.rs` | Arayüz metinleri |
| `src/texts/to_model.rs` | Ajanlara gönderilen metinler |

## Ajanlar

| Dosya | İçerik |
| --- | --- |
| `src/agents.rs`, `src/gemini.rs` | `claude`, `codex` ve `agy` süreçleri |
| `src/door.rs` | MCP sunucusu: `bul`, `ac`, `cagir`, `calistir`, `yaz`, `izle` |
| `src/bridge.rs` | Gemini'nin korumalı alanından MCP sunucusuna bağlantı |
| `src/approval.rs`, `src/permits.rs` | İzin istekleri ve kalıcı izinler |
| `src/scan.rs` | Disk ve tablo taraması engeli |
| `src/trace.rs`, `src/live.rs` | Komut adımları ve canlı çıktı |
| `src/talk.rs` | Girdi bekleyen komutlar |
| `src/behind.rs` | Arka plandaki komutlar |
| `src/watch.rs` | İzlemeler ve limit sonrası devam |
| `src/follow.rs`, `src/alarm.rs` | Hatırlatmalar ve alarmlar |
| `src/limits.rs`, `src/models.rs` | Limitler ve model listeleri |

Birden çok ajan çalışırken dosyaları yalnızca **Yapan** ajan değiştirir. Diğerleri salt okunur çalışır.

## Veriler

Konum: `~/Library/Application Support/masa`. `MASA_HOME` ile değişir.

| Yer | İçerik |
| --- | --- |
| `jobs/`, `arsiv/`, `arsiv.json` | Sohbetler ve arşiv |
| `duzen.json` | Alanlar, projeler |
| `ekran.json` | Son ekran |
| `settings.json` | Ayarlar |
| `bakilanlar.json` | Son sohbetlerin sırası |
| `izinler.json` | Kalıcı izinler ve reddedilenler |
| `mcp.json`, `girisler.json` | MCP sunucuları ve oturumları |
| `araclar.json` | MCP araç listesi, `masa araclar` ile yenilenir |
| `skills/` | Skill'ler |
| `izle/`, `arkada/` | İzlemeler, arka plan komutları |
| `ekler/` | Yapıştırılan resimler |
| `takip.json`, `alarmlar.json` | Hatırlatmalar, son alarmlar |

Okunamayan `duzen.json` ve `settings.json` dosyaları `.bozuk-…` adıyla saklanır.

### Alarmlar

`alarm.json` dosyasındaki komut dakikada bir çalışır ve Alertmanager alarm listesini yazdırmalıdır. `talimat` isteğe bağlıdır ve ajanlara gönderilir.

```json
{"komut": ["kubectl", "..."], "talimat": "..."}
```

## Sınırlar

- Gemini'nin ağ erişimi kapatılamaz, yalnızca `curl` ve `ssh` gibi programlar engellenir.
- ChatGPT ve Gemini'nin kendi kabuğundaki taramalar engellenmez, yalnızca talimatla yasaklanır.
- ChatGPT ve Gemini'nin proje içinde dosya silmesi yalnızca talimatla yasaktır.
- Betik dosyalarının içindeki taramalar algılanmaz.

## Testler

```sh
cargo test
```

`driver` özelliği pencereyi komutlarla yönetir ([gpui-kit](https://gpui-kit.com)). `MASA_TEST_AGENTS` test ajanlarının klasörüdür, yalnızca geliştirme derlemesinde okunur.
