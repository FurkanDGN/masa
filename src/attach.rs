use std::{
    fs, io,
    path::{Path, PathBuf},
};
use tokio::process::Command;

const OPEN: &str = "<ekler>\n";
const CLOSE: &str = "\n</ekler>";
/// Agents reject or downscale larger images.
const LARGEST_SIDE: u32 = 2000;
const LARGEST_FILE: usize = 3_500_000;

pub fn join(text: &str, files: &[PathBuf]) -> String {
    if files.is_empty() {
        return text.into();
    }
    let gap = if text.is_empty() { "" } else { "\n\n" };
    let files: Vec<_> = files.iter().map(|f| f.display().to_string()).collect();
    format!("{text}{gap}{OPEN}{}{CLOSE}", files.join("\n"))
}

pub fn split(message: &str) -> (&str, Vec<PathBuf>) {
    let parts = message.trim_end().strip_suffix(CLOSE);
    let Some((text, files)) = parts.and_then(|rest| rest.rsplit_once(OPEN)) else {
        return (message, Vec::new());
    };
    let files: Vec<_> = files.lines().map(PathBuf::from).collect();
    match files.iter().all(|f| f.is_absolute()) {
        true => (text.trim_end(), files),
        false => (message, Vec::new()),
    }
}

pub fn merge(messages: &[String]) -> String {
    let (mut texts, mut files) = (Vec::new(), Vec::new());
    for message in messages {
        let (text, more) = split(message);
        texts.extend(Some(text).filter(|text| !text.is_empty()));
        files.extend(more);
    }
    join(&texts.join("\n\n"), &files)
}

pub fn name(file: &Path) -> String {
    let name = file.file_name().unwrap_or(file.as_os_str());
    name.to_string_lossy().into_owned()
}

fn has_extension(file: &Path, known: &[&str]) -> bool {
    let extension = file.extension().unwrap_or_default().to_string_lossy();
    known.contains(&extension.to_lowercase().as_str())
}

const LISTED: usize = 50;

/// `None` when the folder cannot be read.
pub fn newest(folder: &Path) -> Option<Vec<(PathBuf, u64)>> {
    let mut files: Vec<_> = fs::read_dir(folder)
        .ok()?
        .filter_map(|entry| {
            let entry = entry.ok()?;
            if entry.file_name().to_string_lossy().starts_with('.') {
                return None;
            }
            let about = fs::metadata(entry.path()).ok().filter(|m| m.is_file())?;
            let at = about.modified().ok().max(about.created().ok())?;
            let at = at.duration_since(std::time::UNIX_EPOCH).ok()?;
            Some((entry.path(), at.as_millis() as u64))
        })
        .collect();
    files.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    files.truncate(LISTED);
    Some(files)
}

pub fn is_shown(file: &Path) -> bool {
    has_extension(
        file,
        &["png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff"],
    )
}

pub fn is_picture(file: &Path) -> bool {
    is_shown(file) || has_extension(file, &["heic", "heif"])
}

pub fn folder(root: &Path) -> PathBuf {
    root.join("ekler")
}

/// Images are copied because screenshots may be temporary; other files are referenced in place.
pub fn keep(root: &Path, file: &Path) -> io::Result<PathBuf> {
    fs::metadata(file)?;
    if !is_picture(file) || file.starts_with(folder(root)) {
        return Ok(file.into());
    }
    let kept = place(root, &name(file))?;
    fs::copy(file, &kept)?;
    Ok(kept)
}

pub fn save(root: &Path, extension: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    let kept = place(root, &format!("resim.{extension}"))?;
    fs::write(&kept, bytes)?;
    Ok(kept)
}

fn place(root: &Path, name: &str) -> io::Result<PathBuf> {
    let folder = folder(root);
    fs::create_dir_all(&folder)?;
    let plain = |c: char| {
        if c.is_alphanumeric() || ".-_".contains(c) {
            c
        } else {
            '-'
        }
    };
    let name: String = name.chars().map(plain).collect();
    let mut number = crate::model::now_millis();
    loop {
        let file = folder.join(format!("{number}-{name}"));
        if !file.exists() {
            return Ok(file);
        }
        number += 1;
    }
}

fn shrunk(root: &Path, file: &Path) -> PathBuf {
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    folder(root).join(format!("{stem}-kucuk.jpg"))
}

pub fn forget(root: &Path, files: &[PathBuf]) {
    for file in files.iter().filter(|f| f.parent() == Some(&folder(root))) {
        fs::remove_file(file).ok();
        fs::remove_file(shrunk(root, file)).ok();
    }
}

pub struct Picture {
    pub file: PathBuf,
    pub kind: &'static str,
}

fn kind(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some("image/webp"),
        _ => None,
    }
}

pub async fn pictures(root: &Path, files: &[PathBuf]) -> Vec<Picture> {
    let mut pictures = Vec::new();
    for file in files.iter().filter(|f| is_picture(f)) {
        pictures.extend(picture(root, file).await);
    }
    pictures
}

async fn picture(root: &Path, file: &Path) -> Option<Picture> {
    let bytes = fs::read(file).ok()?;
    let mut sips = Command::new("/usr/bin/sips");
    sips.args(["-g", "pixelWidth", "-g", "pixelHeight"]);
    let sides = crate::output(sips.arg(file)).await.ok()?;
    let sides = String::from_utf8_lossy(&sides.stdout).into_owned();
    let sides = sides
        .split_whitespace()
        .filter_map(|word| word.parse().ok());
    let side: u32 = sides.max()?;
    if let Some(kind) = kind(&bytes)
        && side <= LARGEST_SIDE
        && bytes.len() <= LARGEST_FILE
    {
        return Some(Picture {
            file: file.into(),
            kind,
        });
    }
    let small = shrunk(root, file);
    fs::create_dir_all(folder(root)).ok()?;
    let mut sips = Command::new("/usr/bin/sips");
    sips.args(["-s", "format", "jpeg", "-s", "formatOptions", "85"]);
    if side > LARGEST_SIDE {
        sips.args(["-Z", &LARGEST_SIDE.to_string()]);
    }
    let made = crate::output(sips.arg(file).arg("--out").arg(&small));
    let made = made.await.ok()?;
    (made.status.success() && small.exists()).then_some(Picture {
        file: small,
        kind: "image/jpeg",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_travel_at_the_end_of_the_message() {
        let files = [PathBuf::from("/a/b c.png"), PathBuf::from("/d.pdf")];
        let message = join("bak", &files);
        assert_eq!(split(&message), ("bak", files.to_vec()));
        assert_eq!(split(&join("", &files)), ("", files.to_vec()));
        assert_eq!(split("düz yazı"), ("düz yazı", vec![]));
        let odd = "x <ekler>\ngöreli\n</ekler>";
        assert_eq!(split(odd), (odd, vec![]));
        let both = merge(&[message, "bir de bu".into(), join("", &files[..1])]);
        let (text, all) = split(&both);
        assert_eq!((text, all.len()), ("bak\n\nbir de bu", 3));
    }

    #[tokio::test]
    async fn pictures_are_kept_and_big_ones_shrink() {
        let dir = tempfile::tempdir().unwrap();
        let (root, big) = (dir.path().join("masa"), dir.path().join("ekran, büyük.png"));
        image::RgbaImage::new(2600, 40).save(&big).unwrap();
        let text = dir.path().join("not.txt");
        fs::write(&text, "not").unwrap();
        assert_eq!(keep(&root, &text).unwrap(), text);
        assert!(keep(&root, &dir.path().join("yok.png")).is_err());

        let kept = keep(&root, &big).unwrap();
        fs::remove_file(&big).unwrap();
        assert!(kept.exists() && !name(&kept).contains(','));
        let ready = pictures(&root, &[text, kept.clone()]).await;
        assert_eq!((ready.len(), ready[0].kind), (1, "image/jpeg"));
        forget(&root, &[kept]);
        assert_eq!(fs::read_dir(folder(&root)).unwrap().count(), 0);
    }
}
