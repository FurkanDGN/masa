//! Texts shown to the user.
use crate::model::Way;
use crate::model::{Provider, Tool, now_millis};
use crate::permits::Permit;
use crate::shelf::Sort;
use crate::trace::End;
use crate::watch::Watch;
use std::{fmt::Display, path::Path};

pub const APP: &str = "Masa";

pub const SHORTCUTS: [(&str, &[(&str, &str)]); 4] = [
    (
        "Sohbetler",
        &[
            ("⌘N", "Yeni sohbet"),
            ("⌘E", "Ekranı böl, birleştir"),
            ("⌃Tab", "Öbür yarıya geç"),
            ("⌘K", "Mesajı ertele"),
            ("⌘J", "Okunmamışa geç"),
            ("⇧⌘←  ⇧⌘→", "Sohbetlerde geri, ileri (⌘Ğ  ⌘Ü)"),
            ("⌘F", "Sohbet ara"),
            ("⌘O", "Klasör seç"),
            ("⌘U  ⌘V", "Dosya ekle, resim yapıştır"),
            ("⇧⌘⌫", "Çöpe at"),
            ("⇧⌘T", "Son silineni geri yükle"),
        ],
    ),
    (
        "Sohbet listesi",
        &[
            ("⌘L", "Aç, kapat"),
            ("↑  ↓", "Gez"),
            ("→  ←", "Projeyi aç, kapat"),
            ("Enter", "Sohbete gir"),
            ("⌘N", "Projede yeni sohbet"),
            ("Tab", "Diğer alana geç"),
            ("⌘P  ⇧⌘S", "Sabitle, sırala"),
            ("⌘X  ⌘V", "Kes, yapıştır"),
            ("⌥↑  ⌥↓", "Yukarı, aşağı taşı"),
            ("⌥←  ⌥→", "Alanı sola, sağa taşı"),
            ("⌘R  ⌥⌘R", "Projeyi, alanı yeniden adlandır"),
            ("⇧⌘N  ⌥⌘N", "Yeni proje, yeni alan"),
        ],
    ),
    (
        "Cevaplar",
        &[
            ("⌃1  ⌃2  ⌃3", "Kartı büyüt, küçült"),
            ("⌥⌘1  ⌥⌘2  ⌥⌘3", "Claude, ChatGPT, Gemini ile kontrol et"),
            ("⌘D", "Çizimi büyüt, küçült"),
            ("←  →", "Çizimde önceki, sonraki adım"),
            ("⌘B", "Cevapları birleştir"),
            ("⌘S", "Cevabı not olarak kaydet"),
            ("⇧⌘C", "Cevabı kopyala"),
            ("⌘R", "Hatalı cevabı tekrar dene"),
            ("⌘←  ⌘→", "Sorularda geri, ileri"),
            ("⌘↓", "En alta in"),
        ],
    ),
    (
        "Ajanlar",
        &[
            ("⌘1  ⌘2  ⌘3", "Claude, ChatGPT, Gemini'yi seç"),
            ("⌘G", "Maskotla konuş"),
            ("⌃1  ⌃2  ⌃3", "Maskotun önerisini seç"),
            ("⌃0  ⌃⌫", "Öneriyi ertele, kapat"),
            ("⌘Enter", "İzin ver"),
            ("Esc  ⇧⌘Enter", "Reddet"),
            ("Esc  ⌘.", "Durdur"),
            ("⇧⌘L", "Limitleri göster, gizle"),
            ("⌘,", "Ayarlar"),
            ("⌘⌘", "Bu listeyi aç, kapat"),
        ],
    ),
];

pub const NEW_JOB: &str = "Yeni sohbet";
pub const SPLIT_SHORT: &str = "Böl";
pub const SPLIT: &str = "Ekranı ikiye böl (⌘E)";
pub const CLOSE_HALF: &str = "Bu yarıyı kapat";
pub const NEW_JOB_HERE: &str = "Yeni sohbet  ⌘N";
pub const FIND_JOB: &str = "Başlıklarda ve mesajlarda ara";
pub const AREA_WORK: &str = "İş";
pub const AREA_PERSONAL: &str = "Kişisel";
pub const NO_FOLDER_PROJECT: &str = "Klasörsüz";
pub const NAME: &str = "Adı";
pub const NEW_AREA_KEY: &str = "Yeni alan  ⌥⌘N";
pub fn rest_of_jobs(left_out: usize) -> String {
    match left_out {
        0 => "Daha az göster".into(),
        _ => format!("{left_out} sohbet daha"),
    }
}
pub const NEW_PROJECT: &str = "+ Yeni proje";
pub const REMOVE_AREA: &str = "Alanı sil";
pub const PROJECT_NOT_EMPTY: &str = "Projede sohbet var. Önce taşı veya çöpe at.";
pub const PIN: &str = "Sabitle  ⌘P";
pub const PINNED: &str = "Sabitlenenler";
pub const UNPIN: &str = "Sabitlemeyi kaldır  ⌘P";
pub fn order(sort: Sort) -> &'static str {
    match sort {
        Sort::Manual => "Elle",
        Sort::Recent => "Son kullanılan",
        Sort::Name => "Ada göre",
    }
}
pub const RENAME_AREA: &str = "Alanı yeniden adlandır";
pub const MOVE_TO: &str = "Projeye taşı";
pub const NEW_SHORT: &str = "Yeni";
pub const FIND: &str = "Ara";
pub const KEYS: &str = "Kısayollar";
pub const TRASH_SHORT: &str = "Çöp";
pub const BACK: &str = "Geri";
pub const TRASH_EMPTY: &str = "Çöp kutusu boş. Silinenler 30 gün saklanır.";
pub const SEARCHING_MESSAGES: &str = "Mesajlarda aranıyor";
pub const RECENT_CHATS: &str = "Son sohbetler";
pub const UNREAD_HERE: &str = "okunmamış";
pub const PROJECTS: &str = "Projeler";
pub const NOTHING_FOUND: &str = "Sonuç yok";
pub fn question_of(now: usize, count: usize) -> String {
    format!("Soru {now} / {count}")
}
pub const TRASH: &str = "Çöp kutusu";
pub const PUT_IN_TRASH: &str = "Çöpe at";
pub const RENAME: &str = "Yeniden adlandır";
pub const REMOVE_PROJECT: &str = "Projeyi kaldır";
pub const BACK_TO_JOBS: &str = "Sohbetlere dön";
pub const RESTORE: &str = "Geri yükle";
pub const STILL_RUNNING: &str = "Sohbet çalışıyor. Önce durdur.";
pub const SETTINGS: &str = "Ayarlar";

pub const HELPER: &str = "Maskot";
pub const ASK_HELPER: &str = "Soru sor";
pub const WHAT_DID_I_FORGET: &str = "Ne unuttum?";
pub const HAS_A_QUESTION: &str = "Soru var";
pub const LOOKING_FOR_YOU: &str = "Kontrol ediliyor";
pub const NO_ALARM_LIST: &str = "Alarmlara ulaşılamıyor. VPN kapalı olabilir.";
pub const ALSO_LOOKING: &str = "Yarım kalan işler kontrol ediliyor.";
pub const HOW_TO_START: &str = "Enter gönderir, ⌘K erteler.";
pub const NOT_NOW: &str = "Sonra hatırlat";
pub const NEVER: &str = "Bir daha gösterme";
pub const NOTHING_FORGOTTEN: &str = "Unuttuğun bir şey yok.";
pub const LOOK_INTO_IT: &str = "İncele";
pub const HELPER_SILENT: &str = "cevap gelmedi";
pub const HELPER_TOO_LONG: &str = "çok uzun sürdü";
pub const HELPER_UNCLEAR: &str = "cevap anlaşılamadı";

pub const ASKING: &str = "cevap bekliyor";
pub const FAILED: &str = "hata";
pub const FINISHED: &str = "bitti";
pub const WRITING: &str = "yazıyor";
pub const PARKED: &str = "ertelendi";
pub const THINKING: &str = "düşünüyor";
pub const STOPPED: &str = "durduruldu";
pub const PREVIOUS_QUESTION: &str = "Önceki soru";
pub const NEXT_QUESTION: &str = "Sonraki soru";

pub const PREVIOUS_PICTURE: &str = "Önceki adım";
pub const NEXT_PICTURE: &str = "Sonraki adım";
pub const PLAY_FIGURE: &str = "Oynat";
pub const PAUSE_FIGURE: &str = "Durdur";
pub const REPLAY_FIGURE: &str = "Baştan oynat";
pub const DRAWING: &str = "Çiziyor…";
pub const BROKEN_FIGURE: &str = "Çizim bozuk, gösterilemiyor.";
pub const SHRINK: &str = "Küçült";
pub const ENLARGE: &str = "Büyüt";
pub const MERGE: &str = "Birleştir";
pub const RETRY: &str = "Tekrar dene";
pub const COPY: &str = "Kopyala";
pub const COPIED: &str = "Kopyalandı.";
pub const SAVED_TO_NOTES: &str = "Kaydedildi, aç";
pub const QUESTION: &str = "Soru: ";
pub const NO_SAVED_NOTES: &str =
    "Kayıt yok. Bir cevabın altındaki kaydet düğmesine basınca burada listelenir.";
pub const CHAT_IS_GONE: &str = "Bu sohbet silinmiş.";
pub const GO_TO_CHAT: &str = "Sohbete git";
pub const OPEN_FILE: &str = "Dosyayı aç";
pub const OPEN_FOLDER: &str = "Klasörü aç";
pub const LIST_OPTIONS: &str = "Düzenle";
pub const SEARCH_KEYS: &str = "↑ ↓ seç     Enter aç     Esc kapat";

pub fn save_to(vault: &Path) -> String {
    let name = vault.file_name().unwrap_or_default().to_string_lossy();
    format!("{name} klasörüne kaydet")
}

pub const SHOULD_CHECK: &str = "ile kontrol et";
pub const NOTES: &str = "Beyin";
pub const KEEP: &str = "sakla";
pub const CLIPBOARD: &str = "Pano";
pub const DROP_COPY: &str = "kopyala";

pub const PROMPT: &str = "Mesaj yaz";
pub const SEND: &str = "Gönder";

pub fn recommended(choice: &str) -> String {
    format!("{choice} (Önerilen)")
}
pub const STOP: &str = "Durdur";
pub const PARK: &str = "Ertele";
pub const CLOSE: &str = "Kapat";
pub const OTHER_FOLDER: &str = "Başka klasör seç";
pub const NO_FOLDER: &str = "Klasör yok";
pub const PICK_OR_DROP_FOLDER: &str = "Klasör seç veya sürükle";
pub const PICK: &str = "Seç";
pub const PICK_WHO: &str = "Bir ajan seç.";
pub const ASKED_WITHOUT_NOTES: &str = "Notlar okunamadı, notsuz gönderildi.";
pub const CONNECTION_LOST: &str = "Bağlantı beklenmedik biçimde kapandı";
pub const PICK_NOTES_FIRST: &str = "Önce Ayarlar'dan not klasörünü seç.";
pub const NOT_SAVED: &str = "Kaydedilemedi.";

pub const YES: &str = "İzin ver";
pub const NO: &str = "Reddet";
pub const WANTS_TO_READ: &str = "Klasör dışındaki bir dosyayı okuyacak.";
pub const WANTS_TO_WRITE: &str = "Klasör dışındaki bir dosyayı değiştirecek.";
pub const WANTS_TO_ANSWER: &str = "Komutun sorusunu cevaplayacak";
pub const WANTS_MORE: &str = "Ek izin gerekiyor.";
pub const DOOR_FAILED: &str = "İzin kapısı açılamadı. Masa'yı kapatıp yeniden aç.";
pub const ALREADY_OPEN: &str =
    "Masa zaten açık. İkinci bir pencere için: MASA_HOME=~/masa-deneme cargo run";
pub const SOCKET_FAILED: &str = "izin kapısı açılamadı";
pub const EMPTY_QUESTION: &str = "boş soru";

pub const DONE: &str = "Bitti";
pub const AGENTS: &str = "Ajanlar";
pub const PERMITS: &str = "İzinler";
pub const WINDOW: &str = "Pencere";
pub const MODELS: &str = "Model";
pub const ABOUT_MODELS: &str = "Tüm sohbetlerde geçerli";
pub const AT_WORK: &str = "Çalışma";
pub const SERVICES: &str = "Hesaplar";
pub const CONNECTIONS: &str = "Bağlantılar";
pub const APPROVE_IN_BROWSER: &str = "Tarayıcıda onay bekleniyor";
pub const CONNECTED: &str = "Bağlı";
pub const SIGN_IN_NEEDED: &str = "Giriş gerekiyor";
pub const SIGN_IN_AGAIN: &str = "Yeniden giriş";
pub const SIGN_IN: &str = "Giriş yap";
pub const ABOUT_NOTES: &str =
    "Mesajınla ilgili notlar modele gönderilir. Kaydettiğin cevaplar receipts klasörüne yazılır.";
pub const NO_NOTES_HERE: &str = "Bu klasörde Beyin kurulu değil.";
pub const INSTALLING_NOTES: &str = "~/Beynim klasörüne kuruluyor";
pub const NOTES_OFF: &str = "Kapalı";
pub const NOT_INSTALLED: &str = "Kurulu değil";
pub const REMOVE: &str = "Kaldır";
pub const USE: &str = "Kullan";
pub const INSTALL: &str = "Kur";
pub const PICK_FOLDER: &str = "Klasör seç";

pub const INCOMPLETE_SIGN_IN: &str = "Giriş cevabı eksik";
pub const NO_SIGN_IN_PAGE: &str = "Sunucunun giriş sayfası bulunamadı";
pub const NO_NEW_PROGRAMS: &str = "Sunucu yeni programları kabul etmiyor";
pub const MASA_REFUSED: &str = "Sunucu bağlantıyı reddetti";
pub const NO_CLIENT_ID: &str = "client_id yok";
pub const SIGN_IN_TOO_LONG: &str = "5 dakikada giriş yapılmadı";
pub const SIGN_IN_NOT_APPROVED: &str = "Giriş onaylanmadı";
pub const SIGNED_IN_PAGE: &str = "Giriş yapıldı. Masa'ya dönebilirsin.";

pub const NOTES_SLOW: &str = "Beyin 20 saniyede cevap vermedi";
pub const NOTES_NOT_RUN: &str = "Beyin çalıştırılamadı";
pub const NOTES_UNREADABLE: &str = "Beyin'in cevabı okunamadı";
pub const NO_HOME: &str = "Ev klasörü bulunamadı";
pub const NOTES_FOLDER_TAKEN: &str =
    "~/Beynim klasöründe başka dosyalar var. Beyin oradaysa klasörü elle seç.";
pub const PYTHON_NEEDED: &str = "Python 3.11 veya üstü gerekli. python.org'dan kurup tekrar dene.";
pub const PACKAGE_UNREADABLE: &str = "Beyin paketi açılamadı";
pub const NOTES_FOLDER_FAILED: &str = "~/Beynim oluşturulamadı";
pub const INSTALL_TOO_LONG: &str = "Kurulum 3 dakikada bitmedi";
pub const VERSION_UNKNOWN: &str = "Beyin'in son sürümü öğrenilemedi";
pub const DOWNLOAD_FAILED: &str = "Beyin indirilemedi";
pub const PACKAGE_BROKEN: &str = "İndirilen paket bozuk. Tekrar dene.";
pub const NOTES_NOT_INSTALLED: &str = "Beyin kurulamadı.";
pub const SAVED_FROM_CHAT: &str = "Masa uygulamasındaki sohbetten kaydedildi";

pub const HOME_NOT_FOUND: &str = "ev klasörü bulunamadı";
pub const NO_INPUT: &str = "girdi açılamadı";
pub const NO_ERROR_OUTPUT: &str = "hata çıktısı açılamadı";
pub const NO_OUTPUT: &str = "çıktı açılamadı";
pub const WINDOW_CLOSED: &str = "pencere kapandı";
pub const UNKNOWN_ERROR: &str = "bilinmeyen hata";
pub const GEMINI_FAILED: &str = "Gemini yanıt vermedi";
pub const ALARM_FILE_UNREADABLE: &str = "alarm.json okunamadı";
pub const ALARM_FILE_EMPTY: &str = "alarm.json boş";
pub const NO_REPLY_IN_TIME: &str = "zamanında cevap gelmedi";
pub const ALARMS_UNREADABLE: &str = "alarm listesi okunamadı";
pub const ALARMS_UNCLEAR: &str = "alarm listesi anlaşılamadı";
pub const SERVER_TOO_SLOW: &str = "zamanında cevap vermedi";
pub const NO_DATA_FOLDER: &str = "veri klasörü bulunamadı";

pub fn settings_unreadable(error: &impl Display) -> String {
    format!("Ayarlar okunamadı, bozuk dosya silinmedi: {error:#}")
}

pub fn settings_not_saved(error: &impl Display) -> String {
    format!("Ayarlar kaydedilemedi: {error:#}")
}

pub fn jobs_unreadable(error: &impl Display) -> String {
    format!("Sohbetler okunamadı: {error:#}")
}

pub fn shelf_unreadable(error: &impl Display) -> String {
    format!("Düzen okunamadı, bozuk dosya silinmedi: {error:#}")
}

pub fn shelf_not_saved(error: &impl Display) -> String {
    format!("Düzen kaydedilemedi: {error:#}")
}

pub fn job_not_saved(error: &impl Display) -> String {
    format!("Sohbet kaydedilemedi: {error:#}")
}

pub fn old_job_not_opened(error: &impl Display) -> String {
    format!("Eski sohbet açılamadı: {error:#}")
}

pub fn could_not_look(error: &impl Display) -> String {
    format!("Kontrol edilemedi: {error:#}")
}

pub fn asked_without_notes(error: &impl Display) -> String {
    format!("Notlar okunamadı, notsuz gönderildi. {error:#}")
}

pub fn not_saved(error: &impl Display) -> String {
    format!("Kaydedilemedi. {error:#}")
}

pub fn job_files_unreadable(count: usize) -> String {
    format!("{count} sohbet dosyası okunamadı.")
}

pub fn permission_waits(reason: &str) -> String {
    format!("İzin bekliyor: {reason}")
}

pub fn ask_without(missing: &str) -> String {
    format!("{missing} bu Mac'te bulunamadı.")
}

pub fn job_failed(title: &str) -> String {
    format!("Hata: {title}")
}

pub fn job_finished(title: &str) -> String {
    format!("Bitti: {title}")
}

pub fn agent_missing_now(provider: Provider) -> String {
    format!("{} bu Mac'te bulunamadı.", provider.name())
}

pub fn not_on_this_mac(program: &str) -> String {
    format!("{program} bu Mac'te bulunamadı")
}

pub fn saved_answer(question: &str, author: Provider, answer: &str) -> String {
    format!(
        "{QUESTION}{question}\n\n{} cevabı:\n{answer}",
        author.name()
    )
}

pub fn answer_of(provider: Provider) -> String {
    format!("{} cevabı", provider.name())
}

pub fn days(count: u64) -> String {
    format!("{count} gün kaldı")
}

pub const FROM_YOUR_NOTES: &str = "Notlarından eklendi:";

pub const HANDED_OVER: &str = "devredildi";

pub fn stopped_by(what: &str) -> String {
    match what {
        HANDED_OVER => what.into(),
        _ => format!("{what} ile durduruldu"),
    }
}

pub fn let_go_on(stops: &[Provider], goes_on: &[Provider]) -> String {
    let names = |agents: &[Provider]| {
        let names: Vec<_> = agents.iter().map(|agent| agent.name()).collect();
        names.join(" ve ")
    };
    format!("{} durur, {} devam eder", names(stops), names(goes_on))
}

pub const NO_MODEL: &str = "Model seç";
pub const EFFORT: &str = "Effort";
pub const OLD_MODELS: &str = "Eski modeller";
pub const OWN_EFFORT: &str = "Önerilen effort";
pub const FAST: &str = "Hızlı mod, limiti daha çabuk doldurur";

pub fn with_effort(model: &str, level: &str) -> String {
    match level.is_empty() {
        true => model.into(),
        false => format!("{model} {}", effort(level)),
    }
}

pub const NO_EFFORT: &str = "Bu modelde effort ayarı yok";

pub fn effort(level: &str) -> String {
    if level == "xhigh" {
        return "XHigh".into();
    }
    let (first, others) = level.split_at(level.len().min(1));
    first.to_uppercase() + others
}
pub const HAND_OVER: &str = "Devret";
pub const NO_SECOND: &str = "Bu Mac'te kurulu ikinci bir ajan yok";

pub fn way(way: Way) -> &'static str {
    match way {
        Way::Alone => "Yok",
        Way::Checked => "Kontrol etsin",
        Way::Apart => "O da cevaplasın",
    }
}

pub fn what_happens(targets: &[Provider], way: Way) -> String {
    let writer = targets.first().map_or(PICK_WHO, |p| p.name());
    match (way, targets) {
        (Way::Alone, _) => format!("Yalnız {writer} cevaplar"),
        (Way::Checked, [_, second]) => format!("{writer} yazar, {} kontrol eder", second.name()),
        (Way::Checked, _) => format!("{writer} yazar, {} ajan kontrol eder", targets.len() - 1),
        (Way::Apart, [_, second]) => format!("{writer} ve {} ayrı ayrı cevaplar", second.name()),
        (Way::Apart, _) => format!("{} ajan ayrı ayrı cevaplar", targets.len()),
    }
}

pub fn others_do(targets: &[Provider], way: Way) -> Option<String> {
    match (way, targets) {
        (Way::Checked, [_, second]) => Some(format!("{} kontrol eder", second.name())),
        (Way::Checked, _) => Some(format!("{} ajan kontrol eder", targets.len() - 1)),
        (Way::Apart, [_, second]) => Some(format!("+ {}", second.name())),
        (Way::Apart, _) => Some(format!("+ {} ajan", targets.len() - 1)),
        (Way::Alone, _) => None,
    }
}

pub const SAY_NOW: &str = "Şimdi gönder";
pub const SAY_AFTER: &str = "Sıraya ekle";
pub const ENTER_SAYS_NOW: &str = "Çalışan ajan durmadan okur";
pub const ENTER_SAYS_AFTER: &str = "Cevap bitince gönderilir";
pub const CHECK_TIP: &str = "Cevabı başka bir ajana kontrol ettirir";
pub const MERGE_TIP: &str = "Cevapları tek cevapta toplar · ⌘B";

pub fn waits_to_check(writer: Provider) -> String {
    format!("{} bitince kontrol edecek", writer.name())
}

pub fn let_merge(by: Provider) -> String {
    format!("{} ile birleştir", by.name())
}

pub fn let_check(checker: Provider) -> String {
    format!("{} ile kontrol et", checker.name())
}

pub fn asks_permission(agent: &str) -> String {
    format!("{agent} izin istiyor")
}

pub fn folder_not_opened(folder: &Path) -> String {
    format!("{} klasörü açılamadı", folder.display())
}

pub fn agent_not_started(provider: Provider) -> String {
    format!("{} başlatılamadı", provider.name())
}

pub fn agent_closed_early(provider: Provider, said: &str) -> String {
    format!("{} cevabı bitirmeden kapandı. {said}", provider.name())
}

pub fn notes_error(said: &str) -> String {
    format!("Beyin hata verdi: {said}")
}

pub fn notes_not_installed(said: &str) -> String {
    format!("Beyin kurulamadı. {said}")
}

pub fn odd_version(tag: &str) -> String {
    format!("Beyin'in sürüm adı beklenmedik: {tag}")
}

pub fn no_connection_named(name: &str) -> String {
    format!("{name} yok")
}

pub fn sign_in_refused(code: u16) -> String {
    format!("Sunucu girişi kabul etmedi ({code})")
}

pub fn alarm(text: &str) -> String {
    format!("Alarm: {text}")
}

pub fn alarms(count: usize, first: &str) -> String {
    format!("{count} alarm çalıyor. İlki: {first}")
}

pub fn not_written(path: &Path) -> String {
    format!("{} yazılamadı", path.display())
}

pub fn not_opened(path: &Path) -> String {
    format!("{} açılamadı", path.display())
}

pub fn not_deleted(path: &Path) -> String {
    format!("{} silinemedi", path.display())
}

pub fn not_read(path: &Path) -> String {
    format!("{} okunamadı", path.display())
}

pub fn broken(path: &Path) -> String {
    format!("{} bozuk", path.display())
}

pub fn tools_learned(server: &str, count: usize) -> String {
    format!("{server}: {count} araç")
}

pub fn new_job_in(project: &str) -> String {
    format!("{project} için yeni sohbet")
}

/// Calls whose line makes sense only when it is complete.
pub fn begun(tool: &str) -> Option<&'static str> {
    match tool {
        "yaz" => Some("Komuta yazıyor"),
        "pano_yaz" => Some("Panoya yazıyor"),
        "gorev" => Some("Görev listesini güncelliyor"),
        "ajan" => Some("Alt ajanlara iş veriyor"),
        "swarm_oner" => Some("Swarm öneriyor"),
        _ => None,
    }
}

pub fn step(tool: Tool, what: &str, running: bool) -> String {
    let unnamed = match tool {
        _ if !what.is_empty() => None,
        Tool::Board => None,
        Tool::Think if running => Some("Düşünüyor"),
        Tool::Think => Some("Düşündü"),
        _ if !running => Some("Yarım kalan araç çağrısı"),
        Tool::Read => Some("Dosya okuyor"),
        Tool::Write => Some("Dosya yazıyor"),
        Tool::Run => Some("Komut yazıyor"),
        Tool::Web => Some("Web'de arıyor"),
        Tool::Page => Some("Sayfa açıyor"),
        Tool::Find => Some("Araç arıyor"),
        Tool::Open | Tool::Use | Tool::Other => Some("Araç çağırıyor"),
    };
    if let Some(unnamed) = unnamed {
        return unnamed.into();
    }
    let (now, done) = match tool {
        Tool::Read => ("okuyor", "okudu"),
        Tool::Write => ("yazıyor", "yazdı"),
        Tool::Web => ("web'de arıyor", "web'de aradı"),
        Tool::Page => ("sayfaya bakıyor", "sayfaya baktı"),
        Tool::Find => ("araç arıyor", "araç aradı"),
        Tool::Open => ("açıyor", "açtı"),
        Tool::Use => ("kullanıyor", "kullandı"),
        Tool::Board if !what.is_empty() => return what.into(),
        Tool::Board => return if running { READS_BOARD } else { READ_BOARD }.into(),
        Tool::Run | Tool::Think | Tool::Other => return what.into(),
    };
    let verb = if running { now } else { done };
    match tool {
        Tool::Web | Tool::Page | Tool::Find => format!("{verb}: {what}"),
        _ => format!("{what} {verb}"),
    }
}

pub fn lines(count: usize) -> String {
    format!("{count} satır")
}

pub const CHANGE_NOT_KNOWN: &str = "Değişiklik kaydı yok.";

pub fn steps(tools: &[Tool]) -> String {
    let count = |among: &[Tool]| tools.iter().filter(|t| among.contains(t)).count();
    let mut kinds = [
        (count(&[Tool::Run]), "komut çalıştırdı"),
        (count(&[Tool::Read]), "dosya okudu"),
        (count(&[Tool::Write]), "kez dosya yazdı"),
        (count(&[Tool::Web, Tool::Page]), "kez web'e baktı"),
        (
            count(&[Tool::Find, Tool::Open, Tool::Use, Tool::Other]),
            "araç kullandı",
        ),
        (count(&[Tool::Board]), "kez panoya baktı"),
    ];
    kinds.sort_by_key(|(count, _)| std::cmp::Reverse(*count));
    let kinds = kinds.iter().filter(|(count, _)| *count > 0);
    let kinds: Vec<_> = kinds
        .map(|(count, text)| format!("{count} {text}"))
        .collect();
    kinds.join(", ")
}

pub const RUNS_BEHIND: &str = "arka planda sürüyor";
pub const RAN_BEHIND: &str = "arka planda bitti";
pub const WAITS_FOR_COMMAND: &str = "arka plandaki komutu bekliyor";
pub const WAITS_ITS_TURN: &str = "Cevap bitince gönderilir. Hemen göndermek için Esc.";
pub const SOON_READ: &str = "Ajan birazdan okuyacak";
pub fn typed(text: &str) -> String {
    match text {
        "" => "Komut çıktısını okudu".into(),
        text => format!("Komuta yazdı: {text}"),
    }
}

pub fn chain_step(end: End, seconds: Option<f32>, hidden: bool) -> String {
    let time = seconds
        .filter(|s| *s >= 1.)
        .map(|s| format!("{s:.1} sn").replace('.', ","));
    let end = match end {
        End::Failed(code) => Some(format!("hata {code}")),
        End::Skipped => Some("atlandı".into()),
        End::Last => Some("burada bitti".into()),
        End::Unknown => Some("çıktısı kısaltıldı".into()),
        End::Done if hidden => Some("içinde hata var".into()),
        End::Done => None,
    };
    let parts: Vec<_> = end.into_iter().chain(time).collect();
    parts.join(" · ")
}

pub const NO_STEP_OUTPUT: &str = "Çıktı yok.";
pub const ASK_FIRST: &str = "İzin iste";
pub fn about_asking(on: bool) -> &'static str {
    match on {
        true => "Gönderme, silme ve klasör dışına çıkma için onay gerekir.",
        false => "Gönderme, silme ve klasör dışına çıkma onaysız yapılır.",
    }
}

pub const WIDE_SCANS: &str = "Tarama sınırları";
pub const ABOUT_WIDE_SCANS: &str = "Sınırı aşan komut çalıştırılmaz";
pub const STOP_DISK_SCANS: &str = "Disk taraması";
pub fn about_disk_scans(on: bool) -> &'static str {
    match on {
        true => "Disk ve ev klasöründe izin verilen derinlik",
        false => "Sınır yok",
    }
}
pub fn folders(count: u32) -> String {
    format!("{count} klasör")
}
pub const STOP_TABLE_SCANS: &str = "Veritabanı sorgusu";
pub fn about_table_scans(on: bool) -> &'static str {
    match on {
        true => "Koşulsuz sorguda izin verilen satır sayısı",
        false => "Sınır yok",
    }
}
pub fn rows(count: u64) -> String {
    match count {
        1000.. => format!("{} bin satır", count / 1000),
        _ => format!("{count} satır"),
    }
}

pub const TO_BACKGROUND: &str = "Uzun komutları arka plana al";
pub fn about_background(on: bool) -> &'static str {
    match on {
        true => "Claude ve Gemini komutun bitmesini beklemez.",
        false => "Yalnızca mesaj gönderdiğinde arka plana alınır.",
    }
}
pub fn seconds(seconds: u32) -> String {
    match seconds % 60 {
        0 => format!("{} dakika", seconds / 60),
        _ => format!("{seconds} saniye"),
    }
}

pub const SIDES: &str = "Yan paneller";
pub const SIDE_LISTS: &str = "Açılma gecikmesi";
pub const ABOUT_SIDES: &str = "Fare kenarda bu kadar durunca panel açılır.";
pub const MILLIS: &str = "ms";

pub const GO_ON_AT_RESET: &str = "Limit yenilenince devam et";
pub fn about_going_on(on: bool) -> &'static str {
    match on {
        true => "Masa açıksa yarım kalan sohbetler devam eder.",
        false => "Yarım kalan sohbetler mesaj yazmanı bekler.",
    }
}

pub const ATTACH: &str = "Dosya ekle";
pub const OTHER_FILE: &str = "Başka dosya seç";
pub const CHANGE_FOLDERS: &str = "Klasörler";
pub const NO_FILES: &str = "Dosya yok";
pub const FOLDER_UNREADABLE: &str = "Klasör okunamadı";
pub const READING_FILES: &str = "Yükleniyor";
pub const NO_FILE_FOLDERS: &str = "Listelenecek klasör seçilmedi.";
pub const FILE_FOLDERS: &str = "Dosya ekle menüsündeki klasörler";
pub const AREA_FOLDERS: &str = "Varsayılan klasörler";
pub const ABOUT_AREA_FOLDERS: &str = "Yeni sohbet bu klasörde başlar.";
pub const USUAL_FOLDER: &str = "varsayılan";
pub const LAST_FOLDER: &str = "Son kullanılan klasör";
pub const ADD_FOLDER: &str = "Klasör ekle";
pub const ATTACH_KEY: &str = "Resim, dosya ekle  ⌘U";
pub const DETACH: &str = "Çıkar";

pub fn not_attached(error: &impl Display) -> String {
    format!("Dosya eklenemedi: {error}")
}

pub const NO_ONE: &str = "Yok";
pub const SECOND_AGENT: &str = "İkinci ajan";
pub const LIMITS: &str = "Limitler";
pub const RESETS_IN: &str = "Sıfırlanmasına kalan";
pub const ASKING_LIMITS: &str = "Yükleniyor…";
pub const NO_LIMITS: &str = "limit bilgisi yok";
pub const LIMITS_TOO_LATE: &str = "limit bilgisi alınamadı";

pub fn limit(models: Option<&str>, minutes: u64) -> String {
    let length = match (minutes / 60, minutes / (24 * 60)) {
        (_, 7) => "haftalık".into(),
        (_, days @ 1..) => format!("{days} günlük"),
        (hours, _) => format!("{hours} saatlik"),
    };
    match models {
        Some(models) => format!("{models}, {length}"),
        None if minutes == 7 * 24 * 60 => "Haftalık".into(),
        None => length,
    }
}

pub fn capital(text: &str) -> String {
    let mut rest = text.chars();
    let first = rest.next().map(|c| match c {
        'i' => "İ".into(),
        c => c.to_uppercase().to_string(),
    });
    first.unwrap_or_default() + rest.as_str()
}

pub fn used(percent: u32) -> String {
    format!("%{percent} doldu")
}

pub fn time_left(seconds: u64) -> String {
    let minutes = seconds.div_ceil(60);
    let (days, hours, rest) = (minutes / (24 * 60), minutes / 60 % 24, minutes % 60);
    match (days, hours) {
        (0, 0) => format!("{rest} dk"),
        (0, _) => format!("{hours} sa {rest} dk"),
        _ => format!("{days} gün {hours} sa"),
    }
}

pub const GOES_ON_AT_RESET: &str = "Limit yenilenince devam edecek";
pub const LIMIT_STARTED_OVER: &str = "Limit yenilendi, devam ediyor";

pub fn job_rests(title: &str) -> String {
    format!("Limit doldu, yenilenince devam edecek: {title}")
}

pub const STOP_WATCHING: &str = "İzlemeyi durdur";

pub fn watch_woke(reason: &str) -> String {
    format!("Gerçekleşti: {reason}")
}

pub fn watch_pace(watch: &Watch) -> String {
    let every = |seconds: u64| match seconds {
        ..60 => format!("{seconds} saniye"),
        60..3600 => format!("{} dakika", seconds / 60),
        _ => format!("{} saat", seconds / 3600),
    };
    if watch.limit {
        let left = watch.due.saturating_sub(now_millis()) / 1000;
        return format!("{} sonra", time_left(left));
    }
    match (&watch.at, watch.every) {
        (Some(at), _) if watch.repeat => format!("her gün {at}"),
        (Some(at), _) => format!("saat {at}"),
        (None, Some(seconds)) if watch.command.is_some() => {
            format!("{} arayla bakıyor", every(seconds))
        }
        (None, Some(seconds)) if watch.repeat => format!("{} arayla", every(seconds)),
        (None, Some(seconds)) => format!("{} sonra", every(seconds)),
        (None, None) => "arka planda".into(),
    }
}

pub const GROUP_WAITING: &str = "Okunmamış";
pub const GROUP_RUNNING: &str = "Çalışanlar";
pub const GROUP_WATCHING: &str = "İzlenenler";
pub const GROUP_ALARMS: &str = "Alarmlar";
pub const GROUP_PARKED: &str = "Ertelenenler";
pub const GROUP_RECENT: &str = "Son sohbetler";
pub const TALK_TO_HELPER: &str = "Soru sor veya hatırlatma ekle";
pub const SAY: &str = "Gönder";
pub const FORGOT_KEYS: &str = "⌘G, Enter";
pub const PUT_AWAY: &str = "Okundu";
pub const SHOW_LESS: &str = "Daha az";
pub const SHOW_ALL: &str = "Tümü";
pub const SHOW_WHOLE: &str = "Tamamını göster";
pub const HELPER_READY: &str = "Tamam.";
pub const LET_US_DO_IT: &str = "Başla";
pub const JOB_IS_GONE: &str = "Sohbet silinmiş.";
pub const NO_HELPER_AGENT: &str = "Claude, ChatGPT veya Gemini kurulu olmalı.";
pub const TO_THE_END: &str = "En alta in";
pub const TO_THE_END_KEY: &str = "En alta in (⌘↓)";
pub const NEW_BELOW: &str = "Yeni";

pub fn more(count: usize) -> String {
    format!("{count} tane daha")
}

pub fn cause_of(alarm: &str) -> String {
    format!("{alarm} neden çalıyor?")
}

pub fn could_not_answer(error: &str) -> String {
    format!("Cevap alınamadı: {error}")
}

pub fn ago(millis: u64) -> String {
    let minutes = millis / 60_000;
    match minutes {
        0 => "şimdi".into(),
        1..60 => format!("{minutes} dk önce"),
        60..1440 => format!("{} sa önce", minutes / 60),
        1440..2880 => "dün".into(),
        _ => format!("{} gün önce", minutes / 1440),
    }
}

pub fn summary(waiting: usize, running: usize, alarms: usize) -> String {
    let mut parts = Vec::new();
    if alarms > 0 {
        parts.push(format!("{alarms} alarm çalıyor"));
    }
    if waiting > 0 {
        parts.push(format!("{waiting} okunmamış sohbet"));
    }
    if running > 0 {
        parts.push(format!("{running} sohbet çalışıyor"));
    }
    match parts.is_empty() {
        true => "Okunmamış sohbet yok".into(),
        false => parts.join(", "),
    }
}

pub const REPLY_HERE: &str = "Cevap yaz";
pub const YOU_ARE_HERE: &str = "açık";

pub const NOTHING_RUNS: &str = "Çalışan sohbet yok";

pub fn busy(working: usize, waiting: usize) -> String {
    match (working, waiting) {
        (0, _) => format!("{waiting} okunmamış"),
        (_, 0) => format!("{working} çalışıyor"),
        _ => format!("{working} çalışıyor · {waiting} okunmamış"),
    }
}

pub fn tables(all: usize, working: usize, waiting: usize) -> String {
    format!("{all} sohbet: {}", busy(working, waiting))
}

pub fn lasting(millis: u64) -> String {
    match millis / 60_000 {
        0 => "yeni".into(),
        minutes @ 1..60 => format!("{minutes} dk"),
        minutes => format!("{} sa {} dk", minutes / 60, minutes % 60),
    }
}

pub const NO_MODELS: &str = "Model listesi alınamadı.";
pub const ASKING_MODELS: &str = "Yükleniyor…";

pub fn no_such_file(path: &str) -> String {
    format!("Dosya yerinde yok: {path}")
}

pub fn could_not_open(path: &str) -> String {
    format!("Dosya açılamadı: {path}")
}

pub const ONLY_READ: &str = "dosya değiştirmedi";
pub const CHECKED: &str = "kontrol etti";
pub const CHECKING: &str = "kontrol ediyor";
pub const CHECK_ANYWAY: &str = "Yine de kontrol etsin";

pub fn not_checked(writer: Provider, done: bool, asked: bool, checkers: &[Provider]) -> String {
    let names: Vec<_> = checkers.iter().map(|p| p.name()).collect();
    let skipped = format!("{} kontrol etmedi", names.join(" ve "));
    match (done, asked) {
        (true, true) => format!("{} sana soru sordu, {skipped}", writer.name()),
        (true, false) => skipped,
        (false, _) => format!("{} cevabı bitirmedi, {skipped}", writer.name()),
    }
}

pub fn step_output(output: &str) -> String {
    if let Some(rest) = super::to_model::after_watch_set(output) {
        return format!("Arka planda izleniyor.{rest}");
    }
    if output.starts_with("Permission to use ") && output.trim_end().ends_with("has been denied.") {
        return "İzin verilmedi, çalışmadı.".into();
    }
    match output.strip_prefix("Exit code ") {
        Some(rest) => format!("Hata {rest}"),
        None => output.into(),
    }
}

pub const SENT: &str = "Gönderilen";
pub const CAME: &str = "Gelen";
pub const REST_IS_CUT: &str = "Buradan sonrası eski kayıtta kesilmiş:";

pub fn and_more(count: usize) -> String {
    format!("… {count} tane daha")
}

pub fn only_says_written(output: &str) -> bool {
    let first = output.lines().next().unwrap_or_default();
    first.is_empty()
        || first.starts_with("File created successfully")
        || first.starts_with("The file ") && first.contains(" has been updated successfully")
}

pub fn path(path: &str) -> String {
    let home = dirs::home_dir().map(|home| home.display().to_string());
    match home.and_then(|home| Some(path.strip_prefix(&home)?.to_string())) {
        Some(rest) if rest.starts_with('/') => format!("~{rest}"),
        _ => path.into(),
    }
}

pub const REFUSED: &str = "Reddedilenler";
pub const ABOUT_REFUSED: &str = "İzin verirsen sonraki mesajdan itibaren sorulmaz.";
pub const ALLOWED: &str = "Kalıcı izinler";
pub const ABOUT_ALLOWED: &str = "Tüm sohbetlerde geçerli";
pub const ALWAYS_ALLOW: &str = "Her zaman izin ver";
pub const TAKE_BACK: &str = "İzni kaldır";

pub fn permit(permit: &Permit) -> String {
    let (kind, what) = permit_parts(permit);
    format!("{kind}: {what}")
}

pub fn permit_parts(permit: &Permit) -> (&'static str, String) {
    match permit {
        Permit::Site(host) => ("İnternet", host.clone()),
        Permit::Tool(name) => ("Araç, her içerikle", name.clone()),
        Permit::Read(path) => ("Oku", path.clone()),
        Permit::Write(path) => ("Yaz", path.clone()),
        Permit::Command(command) => {
            let words: Vec<_> = command.split_whitespace().collect();
            ("Komut", words.join(" "))
        }
    }
}

pub const READS_BOARD: &str = "panoyu okuyor";
pub const READ_BOARD: &str = "panoyu okudu";
pub fn sub_agents(names: &str) -> String {
    format!("Alt ajanlar: {names}")
}
pub fn names_of_sub_agents(step: &str) -> Option<&str> {
    step.strip_prefix("Alt ajanlar: ")
}
pub fn posted(text: &str) -> String {
    format!("Panoya yazdı: {text}")
}
pub fn on_the_work_list(act: &str, what: &str) -> String {
    match act {
        "al" => format!("{what} numaralı görevi aldı"),
        "bitir" => format!("{what} numaralı görevi bitirdi"),
        "birak" => format!("{what} numaralı görevi bıraktı"),
        _ => format!("Görev ekledi: {what}"),
    }
}

pub const SUB_AGENTS: &str = "Alt ajanlar";
pub const SWARM: &str = "Swarm";
pub const SWARM_TIP: &str = "Birkaç ajan aynı hedefte birlikte çalışır";
pub const SWARM_TIME: &str = "Süre";
pub const START_SWARM: &str = "Swarm başlat";
pub const SWARM_SUGGESTION: &str = "Swarm önerisi";
pub const OPEN_SWARM: &str = "Swarm'ı aç";
pub const SWARM_STARTED: &str = "Başlattığın swarm";
pub const SWARM_NEEDS_TWO: &str = "Swarm için en az iki ajan seç.";
pub const SWARM_IS_FULL: &str = "Bir swarm'da en fazla sekiz ajan olur.";
pub const SWARM_TIME_IS_UP: &str = "Süre doldu";
pub const SWARM_RESTS: &str = "Çalışan ajan yok";
pub const WORKING: &str = "çalışıyor";
pub const ADD_AGENT: &str = "Ajan ekle";
pub const SWARM_GOAL: &str = "Hedefi yaz, ajanlar işi aralarında bölüşür";
pub const WAITS_FOR_YOU: &str = "cevabını bekliyor";
pub fn one_more(name: &str) -> String {
    format!("{name}: artır")
}
pub fn one_less(name: &str) -> String {
    format!("{name}: azalt")
}
pub const WORKS: &str = "Görevler";
pub const NOBODY: &str = "henüz kimse almadı";
pub const TO_YOU: &str = "sana";
pub const BOARD: &str = "Pano";
pub const BOARD_STARTS: &str = "Ajanlar başlıyor, konuşmaları burada görünecek.";
pub const BOARD_EMPTY: &str = "Pano boş.";
pub const EVERYONE: &str = "Herkes";
pub const WRITES_TO: &str = "Kime:";
pub const WRITE_ON_BOARD: &str = "Panoya yaz";
pub const ANSWER: &str = "Cevapla";
pub const YOU: &str = "Sen";
pub const CALLED_BACK: &str = "Panodan yazıldı, yeniden başladı";
pub fn minutes(minutes: u64) -> String {
    format!("{minutes} dk")
}
pub fn minutes_left(minutes: u64) -> String {
    format!("{minutes} dk kaldı")
}
pub fn more_minutes(minutes: u64) -> String {
    format!("{minutes} dk ekle")
}
pub fn joined(name: &str) -> String {
    format!("{name} katıldı")
}
pub fn swarm_asks(name: &str, text: &str) -> String {
    format!("{name} soruyor: {text}")
}
pub fn answering(name: &str, text: &str) -> String {
    format!("{name} sordu: {text}")
}
pub fn quoted(name: &str, text: &str) -> String {
    format!("{name}: {text}")
}
pub fn done_with(text: &str) -> String {
    format!("bitti · {text}")
}
pub fn asked_by(name: &str, reason: &str) -> String {
    format!("{name}: {reason}")
}
pub const CANCEL: &str = "Vazgeç";
