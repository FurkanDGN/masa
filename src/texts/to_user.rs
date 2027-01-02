//! Every text the user reads: the window, notices, notifications and errors.
use crate::model::{Provider, Tool, now_millis};
use crate::permits::Permit;
use crate::trace::End;
use crate::watch::Watch;
use std::{fmt::Display, path::Path};

pub const APP: &str = "Masa";

/// What the shortcut sheet shows, grouped by when it is useful.
pub const SHORTCUTS: [(&str, &[(&str, &str)]); 4] = [
    (
        "İşler",
        &[
            ("⌘N", "Yeni iş"),
            ("⌘K", "Yazdığını sonraya bırak"),
            ("⌘J", "Seni bekleyen işe geç"),
            ("⇧⌘←  ⇧⌘→", "Sohbetlerde geri, ileri (⌘Ğ  ⌘Ü)"),
            ("⌘F", "İş ara"),
            ("⌘O", "Klasör seç"),
            ("⌘U  ⌘V", "Dosya ekle, kopyaladığın resmi yapıştır"),
            ("⇧⌘⌫", "Çöpe at"),
            ("⇧⌘T", "Son atılanı geri al"),
        ],
    ),
    (
        "Yan liste",
        &[
            ("⌘L", "Aç, kapat"),
            ("↑  ↓", "Gez"),
            ("→  ←", "Projeyi aç, kapat"),
            ("Enter", "Sohbete gir"),
            ("⌘N", "Seçili projede yeni sohbet"),
            ("Tab", "Öbür alana geç"),
            ("⌘P  ⇧⌘S", "İğnele, sıralamayı değiştir"),
            ("⌘X  ⌘V", "Al, buraya koy"),
            ("⌥↑  ⌥↓", "Bir yukarı, bir aşağı taşı"),
            ("⌥←  ⌥→", "Alanın yerini değiştir"),
            ("⌘R  ⌥⌘R", "Projenin, alanın adını değiştir"),
            ("⇧⌘N  ⌥⌘N", "Yeni proje, yeni alan"),
        ],
    ),
    (
        "Cevaplar",
        &[
            ("⌃1  ⌃2  ⌃3", "Kartı büyüt, küçült"),
            ("⌥⌘1  ⌥⌘2  ⌥⌘3", "Claude, ChatGPT, Gemini denetlesin"),
            ("⌘D", "Çizimi büyüt, küçült"),
            ("←  →", "Çizimde önceki, sonraki adım"),
            ("⌘B", "Hepsini birleştir"),
            ("⌘S", "Beyin'e kaydet"),
            ("⇧⌘C", "Cevabı kopyala"),
            ("⌘R", "Olmayanı tekrar dene"),
            ("⌘←  ⌘→", "Sorularda geri, ileri"),
            ("⌘↓", "Cevabın en altı"),
        ],
    ),
    (
        "Ajanlar",
        &[
            ("⌘1  ⌘2  ⌘3", "Claude, ChatGPT, Gemini'yi seç"),
            ("⌘G", "Özet ve maskotla konuş (boşken Enter: ne unuttum?)"),
            ("⌃1  ⌃2  ⌃3", "Maskotun önerisini seç"),
            ("⌃0  ⌃⌫", "Öneri sonra gelsin, hiç gelmesin"),
            ("⌘Enter", "İzin ver"),
            ("Esc  ⇧⌘Enter", "İzin verme"),
            ("Esc  ⌘.", "Durdur"),
            ("⇧⌘L", "Kullanım limitlerini göster, kapat"),
            ("⌘,", "Ayarlar"),
            ("⌘⌘", "Bu listeyi aç, kapat"),
        ],
    ),
];

// The list on the left
pub const NEW_JOB: &str = "Yeni iş";
pub const NEW_JOB_HERE: &str = "Bu projede yeni sohbet  ⌘N";
pub const FIND_JOB: &str = "İş ara";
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
pub const NEW_PROJECT: &str = "Yeni proje";
pub const REMOVE_AREA: &str = "Bu alanı kaldır";
pub const PROJECT_NOT_EMPTY: &str = "Bu projede sohbet var. Önce onları taşı ya da çöpe at.";
pub const PIN: &str = "İğnele  ⌘P";
pub const PINNED: &str = "İğneli";
pub const UNPIN: &str = "İğneyi çıkar  ⌘P";
pub const SORT: &str = "Sıralamayı değiştir  ⇧⌘S";
pub const SORT_MANUAL: &str = "Elle";
pub const SORT_RECENT: &str = "Son";
pub const SORT_NAME: &str = "A-Z";
pub const TRASH: &str = "Çöp kutusu";
pub const PUT_IN_TRASH: &str = "Çöpe at";
pub const RENAME: &str = "Adını değiştir";
pub const REMOVE_PROJECT: &str = "Projeyi kaldır";
pub const BACK_TO_JOBS: &str = "İşlere dön";
pub const RESTORE: &str = "Geri al";
pub const STILL_RUNNING: &str = "Bu iş hâlâ sürüyor. Önce durdur.";
pub const SETTINGS: &str = "Ayarlar";

// The helper
pub const HELPER: &str = "Maskot";
pub const WHAT_DID_I_FORGET: &str = "Ne unuttum?";
pub const HAS_A_QUESTION: &str = "Sana bir şey soracağım";
pub const LOOKING_FOR_YOU: &str = "Senin için bakıyorum";
pub const NO_ALARM_LIST: &str = "Alarmlara ulaşamıyorum, VPN kapalı olabilir.";
pub const ALSO_LOOKING: &str = "Ben de unuttuğun bir şey var mı diye bakıyorum.";
pub const HOW_TO_START: &str = "Yaz, Enter'a bas. Şimdi sırası değilse ⌘K ile sonraya bırak.";
pub const NOT_NOW: &str = "Sonra";
pub const NEVER: &str = "Boş ver";
pub const NOTHING_FORGOTTEN: &str = "Baktım, şu an unuttuğun bir şey görmüyorum.";
pub const LOOK_INTO_IT: &str = "Nedenine bak";
pub const HELPER_SILENT: &str = "cevap gelmedi";
pub const HELPER_TOO_LONG: &str = "çok uzun sürdü";
pub const HELPER_UNCLEAR: &str = "cevap anlaşılamadı";

// How a job is doing
pub const ASKING: &str = "sana soruyor";
pub const FAILED: &str = "hata var";
pub const FINISHED: &str = "bitti";
pub const WRITING: &str = "yazıyor";
pub const PARKED: &str = "sonra";
pub const THINKING: &str = "düşünüyor";
pub const STOPPED: &str = "durduruldu";
pub const PREVIOUS_QUESTION: &str = "Önceki soru";
pub const NEXT_QUESTION: &str = "Sonraki soru";

// What an agent is doing

// Answers
pub const PREVIOUS_PICTURE: &str = "Önceki adım";
pub const NEXT_PICTURE: &str = "Sonraki adım";
pub const PLAY_FIGURE: &str = "Oynat";
pub const PAUSE_FIGURE: &str = "Durdur";
pub const REPLAY_FIGURE: &str = "Baştan oynat";
pub const DRAWING: &str = "Çiziyor…";
pub const BROKEN_FIGURE: &str = "Buradaki çizim bozuk geldi, gösteremiyorum.";
pub const SHRINK: &str = "Küçült";
pub const ENLARGE: &str = "Büyüt";
pub const MERGE: &str = "Birleştir";
pub const RETRY: &str = "Tekrar dene";
pub const COPY: &str = "Kopyala";
pub const COPIED: &str = "Kopyalandı.";
pub const SAVED_TO_NOTES: &str = "Beyin'e kaydedildi";
pub const SAVE_TO_NOTES: &str = "Beyin'e kaydet";
pub const SHOULD_CHECK: &str = "denetlesin";
pub const NOTES: &str = "Beyin";
pub const KEEP: &str = "sakla";
pub const CLIPBOARD: &str = "Pano";
pub const DROP_COPY: &str = "kopyala";

// Asking
pub const PROMPT: &str = "Ne yapalım?";
pub const SEND: &str = "Gönder";
pub const STOP: &str = "Durdur";
pub const PARK: &str = "Sonraya bırak";
pub const CLOSE: &str = "Kapat";
pub const NO_FOLDER: &str = "Klasör yok";
pub const PICK_OR_DROP_FOLDER: &str = "Klasör seç ya da buraya sürükle";
pub const PICK: &str = "Seç";
pub const PICK_WHO: &str = "Kime soracağını seç.";
pub const ASKED_WITHOUT_NOTES: &str = "Notlara bakılamadı, notsuz soruldu.";
pub const CONNECTION_LOST: &str = "Bağlantı beklenmedik biçimde kapandı";
pub const PICK_NOTES_FIRST: &str = "Önce Ayarlar'dan not klasörünü seç.";
pub const NOT_SAVED: &str = "Kaydedilemedi.";

// Permission
pub const YES: &str = "Evet, yap";
pub const NO: &str = "Hayır";
pub const WANTS_TO_READ: &str = "Klasör dışındaki bir dosyayı okumak istiyor.";
pub const WANTS_TO_WRITE: &str = "Klasör dışındaki bir dosyayı değiştirmek istiyor.";
pub const WANTS_TO_ANSWER: &str = "Komutun sorusuna cevap vermek istiyor";
pub const WANTS_MORE: &str = "Kendi izninin dışında bir iş yapmak istiyor.";
pub const DOOR_FAILED: &str = "İzin kapısı açılamadı. Masa'yı kapatıp yeniden aç.";
pub const ALREADY_OPEN: &str = "Masa zaten açık. Yanında bir tane daha denemek için ayrı klasör ver: MASA_HOME=~/masa-deneme cargo run";
pub const SOCKET_FAILED: &str = "izin kapısı açılamadı";
pub const EMPTY_QUESTION: &str = "boş soru";

// Settings
pub const DONE: &str = "Bitti";
pub const AGENTS: &str = "Ajanlar";
pub const PERMITS: &str = "İzinler";
pub const WINDOW: &str = "Pencere";
pub const MODELS: &str = "Model";
pub const ABOUT_MODELS: &str = "Bütün sohbetlerde geçerli.";
pub const AT_WORK: &str = "Çalışırken";
pub const SERVICES: &str = "Hesaplar";
pub const CONNECTIONS: &str = "Bağlantılar";
pub const APPROVE_IN_BROWSER: &str = "Tarayıcıda onaylamanı bekliyor";
pub const CONNECTED: &str = "Bağlı";
pub const SIGN_IN_NEEDED: &str = "Giriş gerekiyor";
pub const SIGN_IN_AGAIN: &str = "Yeniden giriş";
pub const SIGN_IN: &str = "Giriş yap";
pub const ABOUT_NOTES: &str = "Her soruda bu klasördeki ilgili notlar da modele gider.";
pub const NO_NOTES_HERE: &str = "Bu klasörde Beyin kurulu değil.";
pub const INSTALLING_NOTES: &str = "~/Beynim klasörüne kuruluyor";
pub const NOTES_OFF: &str = "Kapalı";
pub const NOT_INSTALLED: &str = "Kurulu değil";
pub const REMOVE: &str = "Kaldır";
pub const USE: &str = "Kullan";
pub const INSTALL: &str = "Kur";
pub const PICK_FOLDER: &str = "Klasör seç";

// Signing in
pub const INCOMPLETE_SIGN_IN: &str = "Giriş cevabı eksik";
pub const NO_SIGN_IN_PAGE: &str = "Sunucunun giriş sayfası bulunamadı";
pub const NO_NEW_PROGRAMS: &str = "Sunucu yeni programları kabul etmiyor";
pub const MASA_REFUSED: &str = "Sunucu masa'yı kabul etmedi";
pub const NO_CLIENT_ID: &str = "client_id yok";
pub const SIGN_IN_TOO_LONG: &str = "5 dakikada giriş yapılmadı";
pub const SIGN_IN_NOT_APPROVED: &str = "Giriş onaylanmadı";
pub const SIGNED_IN_PAGE: &str = "Oldu. masa'ya dönebilirsin.";

// Notes (Beyin)
pub const NOTES_SLOW: &str = "Beyin 20 saniyede cevap vermedi";
pub const NOTES_NOT_RUN: &str = "Beyin çalıştırılamadı";
pub const NOTES_UNREADABLE: &str = "Beyin'in cevabı okunamadı";
pub const NO_HOME: &str = "Ev klasörü bulunamadı";
pub const NOTES_FOLDER_TAKEN: &str =
    "~/Beynim klasöründe başka dosyalar var, dokunmadım. Beyin oradaysa Klasör seç'e bas.";
pub const PYTHON_NEEDED: &str =
    "Python 3.11 ya da üstü gerekiyor. python.org'dan kurup tekrar dene.";
pub const PACKAGE_UNREADABLE: &str = "Beyin paketi açılamadı";
pub const NOTES_FOLDER_FAILED: &str = "~/Beynim oluşturulamadı";
pub const INSTALL_TOO_LONG: &str = "Kurulum 3 dakikada bitmedi";
pub const VERSION_UNKNOWN: &str = "Beyin'in son sürümü öğrenilemedi";
pub const DOWNLOAD_FAILED: &str = "Beyin indirilemedi";
pub const PACKAGE_BROKEN: &str = "İnen paket bozuk, kurmadım. Tekrar dene.";
pub const NOTES_NOT_INSTALLED: &str = "Beyin kurulamadı.";
pub const SAVED_FROM_CHAT: &str = "Masa uygulamasındaki sohbetten kaydedildi";

// What went wrong
pub const HOME_NOT_FOUND: &str = "ev klasörü bulunamadı";
pub const NO_INPUT: &str = "girdi açılamadı";
pub const NO_ERROR_OUTPUT: &str = "hata çıktısı açılamadı";
pub const NO_OUTPUT: &str = "çıktı açılamadı";
pub const WINDOW_CLOSED: &str = "pencere kapandı";
pub const UNKNOWN_ERROR: &str = "bilinmeyen hata";
pub const GEMINI_FAILED: &str = "Gemini işi bitiremedi";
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
    format!("İşler okunamadı: {error:#}")
}

pub fn shelf_unreadable(error: &impl Display) -> String {
    format!("Düzen okunamadı, bozuk dosya silinmedi: {error:#}")
}

pub fn shelf_not_saved(error: &impl Display) -> String {
    format!("Düzen kaydedilemedi: {error:#}")
}

pub fn job_not_saved(error: &impl Display) -> String {
    format!("İş kaydedilemedi: {error:#}")
}

pub fn old_job_not_opened(error: &impl Display) -> String {
    format!("Eski iş açılamadı: {error:#}")
}

pub fn could_not_look(error: &impl Display) -> String {
    format!("Bakamadım: {error:#}")
}

pub fn asked_without_notes(error: &impl Display) -> String {
    format!("Notlara bakılamadı, notsuz soruldu. {error:#}")
}

pub fn not_saved(error: &impl Display) -> String {
    format!("Kaydedilemedi. {error:#}")
}

pub fn job_files_unreadable(count: usize) -> String {
    format!("{count} iş dosyası okunamadı, yerinde duruyor.")
}

pub fn permission_waits(reason: &str) -> String {
    format!("İzin bekliyor: {reason}")
}

pub fn ask_without(missing: &str) -> String {
    format!("{missing} bu Mac'te bulunamadı. Onsuz sorabilirsin.")
}

pub fn job_failed(title: &str) -> String {
    format!("Olmadı: {title}")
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
    format!("Soru: {question}\n\n{} cevabı:\n{answer}", author.name())
}

pub fn answer_of(provider: Provider) -> String {
    format!("{} cevabı", provider.name())
}

pub fn days(count: u64) -> String {
    format!("{count} gün")
}

pub fn from_your_notes(files: &str) -> String {
    format!("Notlarından eklendi: {files}")
}

pub const HANDED_OVER: &str = "iş devredildi";

pub fn stopped_by(what: &str) -> String {
    match what {
        HANDED_OVER => what.into(),
        _ => format!("{what} ile durduruldu"),
    }
}

pub fn let_go_on(agents: &[Provider]) -> String {
    let names: Vec<_> = agents.iter().map(|agent| agent.name()).collect();
    format!("{} devam etsin", names.join(" ve "))
}

pub const ONE_DOES: &str = "Biri yapsın, öbürü denetlesin";
pub const EACH_ANSWERS: &str = "Her biri ayrı cevaplasın";
pub const WHO_DOES: &str = "İşi yapan:";
pub const WHO_CHANGES: &str = "Dosyaları değiştiren:";
pub const SAY_NOW: &str = "Araya ekle";
pub const SAY_AFTER: &str = "Sıraya koy";
pub const ENTER_SAYS_NOW: &str = "Çalışan ajan bunu işini bırakmadan okur.";
pub const ENTER_SAYS_AFTER: &str = "Şimdiki cevap bitince gider.";
pub const CHECK_TIP: &str = "Yeni bölüm açar, bu cevabın yanlışını arar";
pub const MERGE_TIP: &str = "Yeni bölüm açar, bütün cevaplardan tek cevap yazar · ⌘B";

fn names(agents: &[Provider]) -> String {
    let names: Vec<_> = agents.iter().map(|agent| agent.name()).collect();
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} ve {last}", rest.join(", ")),
        _ => names.join(""),
    }
}

/// What will happen with the question, told before it is sent.
pub fn plan(doer: Provider, others: &[Provider], check: bool) -> String {
    let (doer, others) = (doer.name(), names(others));
    match check {
        true => format!(
            "{doer} işi yapar, dosyaları değiştirebilir. Bitince {others} cevabın yanlışını arar, dosyalara dokunmaz."
        ),
        false => format!(
            "{doer} ve {others} aynı anda, birbirini görmeden cevaplar. Dosyaları yalnız {doer} değiştirebilir."
        ),
    }
}

pub fn plan_handing_over(stops: &[Provider], goes_on: &[Provider]) -> String {
    format!("{} durur, işi {} sürdürür.", names(stops), names(goes_on))
}

pub fn send_to(agent: Provider) -> &'static str {
    match agent {
        Provider::Claude => "Claude'a gönder",
        Provider::Chatgpt => "ChatGPT'ye gönder",
        Provider::Gemini => "Gemini'ye gönder",
    }
}

pub fn waits_to_check(writer: Provider) -> String {
    format!("{} bitince denetleyecek", writer.name())
}

pub fn let_merge(by: Provider) -> String {
    format!("{} tek cevapta birleştirsin", by.name())
}

pub fn let_check(checker: Provider) -> String {
    format!("{} denetlesin", checker.name())
}

pub fn asks_permission(agent: &str) -> String {
    format!("{agent} senden izin istiyor")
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

/// One thing an agent did, or is doing.
pub fn step(tool: Tool, what: &str, running: bool) -> String {
    let (now, done) = match tool {
        Tool::Read => ("okuyor", "okudu"),
        Tool::Write => ("yazıyor", "yazdı"),
        Tool::Web => ("web'de arıyor", "web'de aradı"),
        Tool::Page => ("sayfaya bakıyor", "sayfaya baktı"),
        Tool::Find => ("araç arıyor", "araç aradı"),
        Tool::Open => ("açıyor", "açtı"),
        Tool::Use => ("kullanıyor", "kullandı"),
        Tool::Run | Tool::Other => return what.into(),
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

pub const CHANGE_NOT_KNOWN: &str = "Ne yazdığı kaydedilmemiş.";

/// Many steps in one line, the most common kind first.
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
pub const WAITS_FOR_COMMAND: &str = "arkadaki komutu bekliyor";
pub const WAITS_ITS_TURN: &str = "Cevap bitince gidecek. Esc hemen gönderir.";
pub const SOON_READ: &str = "Birazdan okuyacak.";
pub fn typed(text: &str) -> String {
    match text {
        "" => "Komutu dinledi".into(),
        text => format!("Komuta yazdı: {text}"),
    }
}

/// One command of a chain: its exit code when it failed, and its time.
pub fn chain_step(end: End, seconds: Option<f32>, hidden: bool) -> String {
    // Only a wait worth noticing is told.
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
pub const ASK_FIRST: &str = "Önce bana sor";
pub fn about_asking(on: bool) -> &'static str {
    match on {
        true => "Göndermeden, silmeden ve klasör dışına çıkmadan önce izin istiyorlar.",
        false => "Şu an sormadan gönderiyor, siliyor ve klasör dışına çıkıyorlar.",
    }
}

pub const WIDE_SCANS: &str = "Büyük taramalar";
pub const ABOUT_WIDE_SCANS: &str = "Açıkken Masa bu komutları hiç başlatmaz";
pub const STOP_DISK_SCANS: &str = "Diski baştan sona taramasın";
pub fn about_disk_scans(on: bool) -> &'static str {
    match on {
        true => "Bütün diskte ya da ev klasöründe en çok bu kadar derine inebilir.",
        false => "Şu an istedikleri yeri baştan sona tarayabiliyorlar.",
    }
}
pub fn folders(count: u32) -> String {
    format!("{count} klasör")
}
pub const STOP_TABLE_SCANS: &str = "Veritabanını baştan sona okumasın";
pub fn about_table_scans(on: bool) -> &'static str {
    match on {
        true => "Koşulsuz sorgu en çok bu kadar satır isteyebilir.",
        false => "Şu an bütün tabloyu okuyan sorgu çalıştırabiliyorlar.",
    }
}
pub fn rows(count: u64) -> String {
    match count {
        1000.. => format!("{} bin satır", count / 1000),
        _ => format!("{count} satır"),
    }
}

pub const TO_BACKGROUND: &str = "Uzun komut arkaya geçsin";
pub fn about_background(on: bool) -> &'static str {
    match on {
        true => "Claude ve Gemini komutu beklemez, bitince sonucuna döner.",
        false => "Şu an yalnız sen yazınca arkaya geçiyor.",
    }
}
pub fn seconds(seconds: u32) -> String {
    match seconds % 60 {
        0 => format!("{} dakika", seconds / 60),
        _ => format!("{seconds} saniye"),
    }
}

pub const SIDES: &str = "Kenar listeleri";
pub const SIDE_LISTS: &str = "Açılma süresi";
pub const ABOUT_SIDES: &str = "Fare kenarda bu kadar durunca açılır.";
pub const MILLIS: &str = "ms";

pub const GO_ON_AT_RESET: &str = "Limit açılınca kendisi sürdürsün";
pub fn about_going_on(on: bool) -> &'static str {
    match on {
        true => "Yarıda kalan iş, Masa açıkken kendiliğinden devam eder.",
        false => "Şu an yarıda kalan iş sen yazana kadar bekliyor.",
    }
}

pub const ATTACH: &str = "Ekle";
pub const ATTACH_KEY: &str = "Resim, dosya ekle  ⌘U";
pub const DETACH: &str = "Çıkar";

pub fn not_attached(error: &impl Display) -> String {
    format!("Dosya eklenemedi: {error}")
}

pub const LIMITS: &str = "Limitler";
pub const LIMITS_KEY: &str = "Kullanım limitleri  ⇧⌘L";
pub const ASKING_LIMITS: &str = "Bakıyorum…";
pub const NO_LIMITS: &str = "limit bilgisi gelmedi";
pub const LIMITS_TOO_LATE: &str = "limit bilgisi zamanında gelmedi";

/// The name of a limit by its length, and by its models when it is not for all of them.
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

pub fn used(percent: u32) -> String {
    format!("%{percent} doldu")
}

/// How long until a limit starts over.
pub fn starts_over(seconds: u64) -> String {
    format!("{} sonra sıfırlanır", time_left(seconds))
}

fn time_left(seconds: u64) -> String {
    let minutes = seconds.div_ceil(60);
    let (days, hours, rest) = (minutes / (24 * 60), minutes / 60 % 24, minutes % 60);
    match (days, hours) {
        (0, 0) => format!("{rest} dk"),
        (0, _) => format!("{hours} sa {rest} dk"),
        _ => format!("{days} gün {hours} sa"),
    }
}

pub const GOES_ON_AT_RESET: &str = "Limit açılınca sürecek";
pub const LIMIT_STARTED_OVER: &str = "Limit açıldı, sürdürüyor";

pub fn job_rests(title: &str) -> String {
    format!("Limit doldu, açılınca sürecek: {title}")
}

pub const STOP_WATCHING: &str = "İzlemeyi bırak";

pub fn watch_woke(reason: &str) -> String {
    format!("Beklenen oldu: {reason}")
}

/// How a watch works, in a few words.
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
        (None, None) => "arkada çalışıyor".into(),
    }
}

// The summary on the empty desk
pub const GROUP_WAITING: &str = "Seni bekliyor";
pub const GROUP_RUNNING: &str = "Çalışıyor";
pub const GROUP_WATCHING: &str = "İzleniyor";
pub const GROUP_ALARMS: &str = "Çalan alarmlar";
pub const GROUP_PARKED: &str = "Sonraya bıraktıkların";
pub const GROUP_RECENT: &str = "Son baktıkların";
pub const TALK_TO_HELPER: &str = "Bana sor ya da \"yarın hatırlat\" de";
pub const SAY: &str = "Söyle";
pub const FORGOT_KEYS: &str = "⌘G, Enter";
pub const PUT_AWAY: &str = "Gördüm";
pub const SHOW_LESS: &str = "Daha az";
pub const SHOW_ALL: &str = "Tümü";
pub const SHOW_WHOLE: &str = "Tamamını göster";
pub const HELPER_READY: &str = "Tamam.";
pub const LET_US_DO_IT: &str = "Şimdi yapalım";
pub const JOB_IS_GONE: &str = "O sohbet artık yok.";
pub const NO_HELPER_AGENT: &str = "Konuşabilmem için Claude, ChatGPT ya da Gemini kurulu olmalı.";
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
    format!("Cevap veremedim: {error}")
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
        parts.push(format!("{waiting} iş seni bekliyor"));
    }
    if running > 0 {
        parts.push(format!("{running} iş çalışıyor"));
    }
    match parts.is_empty() {
        true => "Her şey sakin. Ne yapalım?".into(),
        false => format!("{}.", parts.join(", ")),
    }
}

// Other jobs
pub const REPLY_HERE: &str = "Buradan cevap yaz";
pub const YOU_ARE_HERE: &str = "buradasın";

pub const NOTHING_RUNS: &str = "Şu an çalışan iş yok";

pub fn busy(working: usize, waiting: usize) -> String {
    match (working, waiting) {
        (0, _) => format!("{waiting} bekliyor"),
        (_, 0) => format!("{working} çalışıyor"),
        _ => format!("{working} çalışıyor · {waiting} bekliyor"),
    }
}

pub fn tables(all: usize, working: usize, waiting: usize) -> String {
    format!("{all} masa açık: {}", busy(working, waiting))
}

pub fn lasting(millis: u64) -> String {
    match millis / 60_000 {
        0 => "yeni".into(),
        minutes @ 1..60 => format!("{minutes} dk"),
        minutes => format!("{} sa {} dk", minutes / 60, minutes % 60),
    }
}

// Choosing a model
pub const NO_MODELS: &str = "Model listesi alınamadı.";
pub const ASKING_MODELS: &str = "Modeller geliyor";

pub fn own_choice(name: Option<&str>) -> String {
    match name {
        Some(name) => format!("Kendi seçtiği ({name})"),
        None => "Kendi seçtiği".into(),
    }
}

// Links to files
pub fn no_such_file(path: &str) -> String {
    format!("Dosya yerinde yok: {path}")
}

pub fn could_not_open(path: &str) -> String {
    format!("Dosya açılamadı: {path}")
}

// Several agents on one question
pub const ONLY_READ: &str = "yalnız okudu";
pub const CHECKED: &str = "denetledi";
pub const CHECKING: &str = "denetliyor";
pub const NOT_CHECKED: &str = "denetlemedi";

pub fn step_output(output: &str) -> String {
    if let Some(rest) = super::to_model::after_watch_set(output) {
        return format!("Arkada bekliyor, olunca burada haber verir.{rest}");
    }
    // Claude repeats the whole command when it was refused.
    if output.starts_with("Permission to use ") && output.trim_end().ends_with("has been denied.") {
        return "İzin verilmedi, çalışmadı.".into();
    }
    match output.strip_prefix("Exit code ") {
        Some(rest) => format!("Hata {rest}"),
        None => output.into(),
    }
}

/// A file that was written says so by itself.
pub fn only_says_written(output: &str) -> bool {
    let first = output.lines().next().unwrap_or_default();
    first.is_empty()
        || first.starts_with("File created successfully")
        || first.starts_with("The file ") && first.contains(" has been updated successfully")
}

/// A path under the user's own folder, without the part that is always the same.
pub fn path(path: &str) -> String {
    let home = dirs::home_dir().map(|home| home.display().to_string());
    match home.and_then(|home| Some(path.strip_prefix(&home)?.to_string())) {
        Some(rest) if rest.starts_with('/') => format!("~{rest}"),
        _ => path.into(),
    }
}

// Refused and allowed
pub const REFUSED: &str = "Son reddedilenler";
pub const ABOUT_REFUSED: &str =
    "Hep izin verdiğin, bir sonraki mesajından başlayarak sorulmadan geçer.";
pub const ALLOWED: &str = "Kalıcı izinler";
pub const ABOUT_ALLOWED: &str = "Bütün sohbetlerde geçerli.";
pub const ALWAYS_ALLOW: &str = "Hep izin ver";
pub const TAKE_BACK: &str = "Geri al";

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
