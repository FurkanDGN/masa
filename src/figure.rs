//! Parses ```cizim blocks and lays them out.
use crate::{icons, texts::to_user};
use serde::{Deserialize, Deserializer};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::Arc,
};

const FENCE: &str = "```cizim";
const CHOICES: &str = "```secenek";
const PAD: f32 = 20.;
const NAME: f32 = 14.;
const SMALL: f32 = 12.;

pub type Rgba = [f32; 4];
pub type Measure<'a> = &'a dyn Fn(&str, f32, bool) -> f32;

#[derive(Debug, PartialEq)]
pub enum Part<'a> {
    Text(&'a str),
    Figure(&'a str),
    Choices(&'a str),
    Unfinished,
}

pub fn split(text: &str, growing: bool) -> Vec<Part<'_>> {
    let mut parts = Vec::new();
    let (mut start, mut at, mut inside) = (0, 0, None);
    for line in text.split_inclusive('\n') {
        let next = at + line.len();
        let bare = line.trim();
        match inside {
            None if bare == FENCE || bare == CHOICES => {
                parts.push(Part::Text(&text[start..at]));
                inside = Some((next, bare == CHOICES));
            }
            Some((from, choices)) if bare == "```" => {
                parts.push(match choices {
                    true => Part::Choices(&text[from..at]),
                    false => Part::Figure(&text[from..at]),
                });
                (inside, start) = (None, next);
            }
            None if growing
                && next == text.len()
                && !bare.is_empty()
                && (FENCE.starts_with(bare) || CHOICES.starts_with(bare)) =>
            {
                parts.push(Part::Text(&text[start..at]));
                start = next;
            }
            _ => {}
        }
        at = next;
    }
    match inside {
        Some((_, true)) if growing => {}
        Some(_) if growing => parts.push(Part::Unfinished),
        Some((from, true)) => parts.push(Part::Choices(&text[from..])),
        Some((from, false)) => parts.push(Part::Figure(&text[from..])),
        None => parts.push(Part::Text(&text[start..])),
    }
    parts.retain(|part| !matches!(part, Part::Text(text) if text.trim().is_empty()));
    if !growing && let Some(Part::Text(text)) = parts.last() {
        let text = *text;
        parts.pop();
        parts.extend(cut_questions(text));
        parts.retain(|part| !matches!(part, Part::Text(text) if text.trim().is_empty()));
    }
    parts
}

/// The end of a list of numbered answers that directly follows a question, as some agents write
/// what they ask with their own tool.
fn listed_answers(text: &str) -> usize {
    let (mut at, mut count) = (0, 0);
    for line in text.split_inclusive('\n') {
        let number = format!("- [{}] ", count + 1);
        if !line.trim_start().starts_with(&number) {
            break;
        }
        (at, count) = (at + line.len(), count + 1);
    }
    if count > 1 { at } else { 0 }
}

/// Cuts the questions out of a text that ends with their answers.
fn cut_questions(text: &str) -> Vec<Part<'_>> {
    let (mut parts, mut start, mut at) = (Vec::new(), 0, 0);
    let mut asked = false;
    while at < text.len() {
        let end = text[at..].find('\n').map_or(text.len(), |end| at + end + 1);
        let listed = if asked {
            listed_answers(&text[at..])
        } else {
            0
        };
        if listed > 0 {
            parts.push(Part::Text(&text[start..at]));
            parts.push(Part::Choices(&text[at..at + listed]));
            (at, asked) = (at + listed, false);
            start = at;
            continue;
        }
        let line = text[at..end].trim();
        asked = line.ends_with('?') || asked && line.is_empty();
        at = end;
    }
    match text[start..].trim().is_empty() && !parts.is_empty() {
        true => parts,
        false => vec![Part::Text(text)],
    }
}

#[derive(Debug, PartialEq)]
pub struct Asked {
    pub question: String,
    pub choices: Vec<String>,
}

/// What an answer asks at its end.
pub fn asked(text: &str) -> Vec<Asked> {
    let parts = split(text, false);
    if !matches!(parts.last(), Some(Part::Choices(_))) {
        return Vec::new();
    }
    let mut question = "";
    let mut asked = Vec::new();
    for part in parts {
        match part {
            Part::Text(text) => {
                question = text.trim().lines().next_back().unwrap_or_default().trim();
            }
            Part::Choices(lines) => asked.push(Asked {
                question: std::mem::take(&mut question).into(),
                choices: choice_lines(lines),
            }),
            _ => {}
        }
    }
    asked.retain(|asked| !asked.choices.is_empty());
    asked
}

pub fn choice_lines(lines: &str) -> Vec<String> {
    let lines = lines.lines().map(|line| {
        let line = line.trim().trim_start_matches("- ");
        let numbered = line
            .strip_prefix('[')
            .and_then(|line| line.split_once("] "));
        let line = match numbered {
            Some((number, rest)) if number.parse::<u8>().is_ok() => rest.trim(),
            _ => line,
        };
        const BEST: &str = "(Recommended)";
        let best = line.strip_prefix(BEST).or(line.strip_suffix(BEST));
        best.map_or(line.into(), |line| to_user::recommended(line.trim()))
    });
    lines.filter(|line| !line.is_empty()).take(6).collect()
}

pub fn plain_text(text: &str) -> String {
    let parts = split(text, false).into_iter().map(|part| match part {
        Part::Text(text) => text.trim().to_string(),
        Part::Figure(source) => Spec::read(source).map_or(String::new(), |s| s.told()),
        Part::Choices(lines) => lines.trim().to_string(),
        Part::Unfinished => String::new(),
    });
    let parts: Vec<_> = parts.filter(|part| !part.is_empty()).collect();
    parts.join("\n\n")
}

fn words<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    Ok(plain(&Value::deserialize(from)?))
}

fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Item {
    #[serde(deserialize_with = "words")]
    id: String,
    #[serde(deserialize_with = "words")]
    ad: String,
    #[serde(rename = "not", deserialize_with = "words")]
    note: String,
    #[serde(deserialize_with = "words")]
    simge: String,
    #[serde(deserialize_with = "words")]
    renk: String,
    #[serde(deserialize_with = "words")]
    grup: String,
    #[serde(deserialize_with = "words")]
    zaman: String,
    #[serde(deserialize_with = "words")]
    sekil: String,
    maddeler: Vec<String>,
    gizli: bool,
    x: f32,
    y: f32,
    en: f32,
    boy: f32,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Step {
    anlat: String,
    yak: Vec<String>,
    degis: BTreeMap<String, Value>,
    degerler: Value,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Series {
    ad: String,
    degerler: Vec<f64>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Akis,
    Sahne,
    Grafik,
    Karsilastir,
    Zaman,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Spec {
    tur: Kind,
    #[serde(default)]
    baslik: String,
    #[serde(default)]
    yon: String,
    #[serde(default)]
    bicim: String,
    #[serde(default)]
    birim: String,
    #[serde(default)]
    parcalar: Vec<Value>,
    #[serde(default)]
    oklar: Vec<Vec<String>>,
    #[serde(default)]
    degerler: Value,
    #[serde(default)]
    etiketler: Vec<Value>,
    #[serde(default)]
    seriler: Vec<Series>,
    #[serde(default)]
    cizimler: BTreeMap<String, String>,
    #[serde(default)]
    adimlar: Vec<Step>,
}

impl Spec {
    pub fn read(source: &str) -> Result<Self, String> {
        let spec: Self = serde_json::from_str(source).map_err(|error| error.to_string())?;
        let empty = match spec.tur {
            Kind::Grafik => {
                pairs(&spec.degerler).is_empty()
                    && spec.seriler.iter().all(|s| s.degerler.is_empty())
            }
            _ => spec.items(0).is_empty(),
        };
        match empty {
            true => Err("boş".into()),
            false => Ok(spec),
        }
    }

    pub fn title(&self) -> &str {
        &self.baslik
    }

    pub fn steps(&self) -> usize {
        self.adimlar.len().max(1)
    }

    pub fn caption(&self, step: usize) -> &str {
        self.adimlar.get(step).map_or("", |s| &s.anlat)
    }

    fn told(&self) -> String {
        let items = self.items(0).into_iter().flat_map(|item| {
            let name = [item.zaman, item.ad].join(" ").trim().to_string();
            std::iter::once(name).chain(item.maddeler)
        });
        let numbers = pairs(&self.degerler).into_iter();
        let numbers = numbers.map(|(name, value)| format!("{name}: {}", self.number(value)));
        let steps = self.adimlar.iter().map(|step| step.anlat.clone());
        let lines: Vec<String> = match self.adimlar.is_empty() {
            true => items.chain(numbers).collect(),
            false => steps.collect(),
        };
        let lines = std::iter::once(self.baslik.clone()).chain(lines);
        let lines: Vec<_> = lines.filter(|line| !line.is_empty()).collect();
        lines.join("\n")
    }

    fn items(&self, step: usize) -> Vec<Item> {
        let read = |raw: &Value| {
            let mut raw = raw.clone();
            let mut item: Item = serde_json::from_value(raw.clone()).unwrap_or_default();
            if item.id.is_empty() {
                item.id = [&item.ad, &item.zaman]
                    .into_iter()
                    .find(|name| !name.is_empty())
                    .cloned()
                    .unwrap_or_default();
            }
            let id = item.id.clone();
            for change in self.adimlar.iter().take(step + 1) {
                if let (Some(raw), Some(Value::Object(new))) =
                    (raw.as_object_mut(), change.degis.get(&id))
                {
                    raw.extend(new.clone());
                }
            }
            let changed: Item = serde_json::from_value(raw).unwrap_or(item);
            Item { id, ..changed }
        };
        let items = self.parcalar.iter().filter(|raw| raw.is_object());
        items.map(read).filter(|item| !item.id.is_empty()).collect()
    }

    fn arrows(&self) -> Vec<(String, String, String)> {
        let arrows = self.oklar.iter().filter(|arrow| arrow.len() >= 2);
        arrows
            .map(|arrow| {
                let label = arrow.get(2).cloned().unwrap_or_default();
                (arrow[0].clone(), arrow[1].clone(), label)
            })
            .collect()
    }

    fn arrows_at(&self, step: usize) -> Vec<(String, String, String)> {
        let mut labels: Vec<((String, String), Vec<String>)> = Vec::new();
        for (from, to, label) in self.arrows() {
            let pair = (from, to);
            match labels.iter_mut().find(|(known, _)| *known == pair) {
                Some((_, all)) => all.push(label),
                None => labels.push((pair, vec![label])),
            }
        }
        let one = |((from, to), mut all): ((String, String), Vec<String>)| {
            let lit = (0..=step).filter_map(|ix| self.lit(ix));
            let times = lit.filter(|lit| lit.has_arrow(&from, &to)).count();
            let label = all.swap_remove(times.saturating_sub(1).min(all.len() - 1));
            (from, to, label)
        };
        labels.into_iter().map(one).collect()
    }

    fn lit(&self, step: usize) -> Option<Lit> {
        let yak = &self.adimlar.get(step)?.yak;
        (!yak.is_empty()).then(|| Lit::new(yak))
    }
}

struct Lit {
    names: BTreeSet<String>,
    arrows: BTreeSet<(String, String)>,
}

impl Lit {
    fn new(yak: &[String]) -> Self {
        let (mut names, mut arrows) = (BTreeSet::new(), BTreeSet::new());
        for name in yak {
            let name = name.replace("->", ">").replace('→', ">");
            match name.split_once('>') {
                Some((from, to)) => {
                    let (from, to) = (from.trim().to_string(), to.trim().to_string());
                    names.extend([from.clone(), to.clone()]);
                    arrows.insert((from, to));
                }
                None => {
                    names.insert(name.trim().into());
                }
            }
        }
        Self { names, arrows }
    }

    fn has_arrow(&self, from: &str, to: &str) -> bool {
        match self.arrows.is_empty() {
            true => self.names.contains(from) && self.names.contains(to),
            false => self.arrows.contains(&(from.into(), to.into())),
        }
    }
}

fn pairs(value: &Value) -> Vec<(String, f64)> {
    match value {
        Value::Array(list) => list
            .iter()
            .filter_map(|pair| Some((plain(pair.get(0)?), pair.get(1)?.as_f64()?)))
            .collect(),
        Value::Object(map) => map
            .iter()
            .filter_map(|(name, value)| Some((name.clone(), value.as_f64()?)))
            .collect(),
        _ => Vec::new(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Form {
    Box(f32),
    Oval,
    Text,
    Curve(bool),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Art {
    pub key: String,
    pub svg: String,
    pub ratio: f32,
    pub ink: Option<Rgba>,
}

const LARGEST: usize = 100_000;

impl Art {
    fn own(name: &str, svg: &str) -> Option<Self> {
        let svg = svg.trim();
        let small = svg.to_lowercase();
        // Do not load external images.
        let foreign = ["image", "<!"].iter().any(|word| small.contains(word));
        if svg.len() > LARGEST || !small.starts_with("<svg") || foreign {
            return None;
        }
        let (open, rest) = svg.split_at(svg.find('>')?);
        let read = |name: &str| {
            let open = open.replace('\'', "\"");
            let at = open.find(&format!(" {name}=\""))? + name.len() + 3;
            Some(open[at..].split('"').next()?.to_string())
        };
        let number = |text: &str| text.trim().trim_end_matches("px").parse::<f32>().ok();
        let sides = match read("viewBox") {
            Some(sides) => {
                let sides = sides
                    .split([' ', ','])
                    .filter_map(number)
                    .collect::<Vec<_>>();
                (*sides.get(2)?, *sides.get(3)?)
            }
            None => (number(&read("width")?)?, number(&read("height")?)?),
        };
        let ratio = sides.0 / sides.1;
        if !ratio.is_finite() || ratio <= 0. {
            return None;
        }
        let space = match open.contains("xmlns=") {
            true => "",
            false => " xmlns=\"http://www.w3.org/2000/svg\"",
        };
        let svg = format!("{open}{space}{rest}").replace("currentColor", "#EDF0F5");
        Some(Self {
            key: name.into(),
            svg,
            ratio: ratio.clamp(0.2, 5.),
            ink: None,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub text: String,
    pub size: f32,
    pub bold: bool,
    pub color: Rgba,
    pub art: Option<Arc<Art>>,
}

impl Line {
    pub fn tall(&self) -> f32 {
        match &self.art {
            Some(art) => self.size / art.ratio + 4.,
            None => (self.size * 1.4).round(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub id: String,
    pub form: Form,
    pub at: [f32; 8],
    pub fill: Rgba,
    pub border: Rgba,
    pub lines: Vec<Line>,
    pub centered: bool,
    pub alpha: f32,
    pub flows: bool,
}

impl Shape {
    fn new(id: impl Into<String>, form: Form, at: [f32; 4]) -> Self {
        Self {
            id: id.into(),
            form,
            at: [at[0], at[1], at[2], at[3], 0., 0., 0., 0.],
            fill: CLEAR,
            border: CLEAR,
            lines: Vec::new(),
            centered: true,
            alpha: 1.,
            flows: false,
        }
    }

    fn label(id: impl Into<String>, at: [f32; 4], lines: Vec<Line>) -> Self {
        Self {
            lines,
            centered: false,
            ..Self::new(id, Form::Text, at)
        }
    }

    pub fn along(&self, t: f32) -> (f32, f32) {
        let (a, b, c, d) = (
            (1. - t).powi(3),
            3. * (1. - t).powi(2) * t,
            3. * (1. - t) * t * t,
            t.powi(3),
        );
        let p = &self.at;
        (
            a * p[0] + b * p[2] + c * p[4] + d * p[6],
            a * p[1] + b * p[3] + c * p[5] + d * p[7],
        )
    }

    pub fn bounds(&self) -> [f32; 4] {
        match self.form {
            Form::Curve(_) => {
                let points = (0..=10).map(|ix| self.along(ix as f32 / 10.));
                points.fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, (x, y)| {
                    [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)]
                })
            }
            _ => {
                let [x, y, w, h, ..] = self.at;
                [x, y, x + w, y + h]
            }
        }
    }
}

pub struct Scene {
    pub height: f32,
    pub intro: Vec<Shape>,
    pub steps: Vec<Vec<Shape>>,
}

pub fn between(from: &[Shape], to: &[Shape], t: f32) -> Vec<Shape> {
    let old: HashMap<&str, &Shape> = from.iter().map(|s| (s.id.as_str(), s)).collect();
    let new: BTreeSet<&str> = to.iter().map(|s| s.id.as_str()).collect();
    let mix = |a: f32, b: f32| a + (b - a) * t;
    let gone = from.iter().filter(|s| !new.contains(s.id.as_str()));
    let gone = gone.map(|shape| Shape {
        alpha: shape.alpha * (1. - t),
        ..shape.clone()
    });
    let here = to.iter().map(|shape| {
        let Some(old) = old.get(shape.id.as_str()).filter(|o| o.form == shape.form) else {
            return Shape {
                alpha: shape.alpha * t,
                ..shape.clone()
            };
        };
        Shape {
            at: std::array::from_fn(|ix| mix(old.at[ix], shape.at[ix])),
            fill: std::array::from_fn(|ix| mix(old.fill[ix], shape.fill[ix])),
            border: std::array::from_fn(|ix| mix(old.border[ix], shape.border[ix])),
            alpha: mix(old.alpha, shape.alpha),
            lines: if t < 0.5 { &old.lines } else { &shape.lines }.clone(),
            ..shape.clone()
        }
    });
    gone.chain(here).collect()
}

const CLEAR: Rgba = [0.; 4];
pub const PAPER: Rgba = [0.078, 0.086, 0.106, 1.];
const INK: Rgba = [0.93, 0.94, 0.96, 1.];
const FAINT: Rgba = [0.62, 0.65, 0.71, 1.];
const QUIET: Rgba = [0.38, 0.41, 0.48, 1.];
pub const DIM: f32 = 0.42;

fn tone(name: &str) -> (Rgba, Rgba) {
    let (fill, border) = match name {
        "mavi" => ([0.12, 0.20, 0.33], [0.36, 0.62, 1.]),
        "yesil" | "yeşil" => ([0.09, 0.23, 0.17], [0.25, 0.81, 0.56]),
        "sari" | "sarı" => ([0.24, 0.20, 0.09], [0.95, 0.76, 0.31]),
        "kirmizi" | "kırmızı" => ([0.28, 0.13, 0.13], [1., 0.45, 0.45]),
        "mor" => ([0.20, 0.15, 0.31], [0.67, 0.55, 1.]),
        _ => ([0.14, 0.15, 0.19], [0.32, 0.35, 0.42]),
    };
    let solid = |c: [f32; 3]| [c[0], c[1], c[2], 1.];
    (solid(fill), solid(border))
}

const SERIES: [&str; 5] = ["mavi", "mor", "yesil", "sari", "kirmizi"];

fn line(text: impl Into<String>, size: f32, bold: bool, color: Rgba) -> Line {
    Line {
        text: text.into(),
        size,
        bold,
        color,
        art: None,
    }
}

fn row(size: f32) -> f32 {
    (size * 1.4).round()
}

fn tall(lines: &[Line]) -> f32 {
    lines.iter().map(Line::tall).sum()
}

fn wrap(text: &str, size: f32, bold: bool, room: f32, measure: Measure) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let last = lines.last_mut().unwrap();
        let joined = [last.as_str(), word].join(" ");
        if measure(joined.trim(), size, bold) <= room {
            *last = joined.trim().into();
            continue;
        }
        if !last.is_empty() {
            lines.push(String::new());
        }
        for letter in word.chars() {
            let last = lines.last_mut().unwrap();
            last.push(letter);
            if last.chars().count() > 1 && measure(last, size, bold) > room {
                last.pop();
                lines.push(letter.into());
            }
        }
    }
    lines
}

fn wrapped(
    text: &str,
    (size, bold, color): (f32, bool, Rgba),
    room: f32,
    measure: Measure,
) -> Vec<Line> {
    if text.trim().is_empty() {
        return Vec::new();
    }
    let lines = wrap(text, size, bold, room, measure).into_iter();
    lines.map(|text| line(text, size, bold, color)).collect()
}

impl Spec {
    pub fn lay_out(&self, width: f32, measure: Measure) -> Scene {
        let width = width.max(200.);
        let mut steps = match self.tur {
            Kind::Akis => self.flow(width, measure),
            Kind::Sahne => self.stage(width, measure),
            Kind::Grafik if !self.seriler.is_empty() || self.bicim.starts_with("ciz") => {
                self.curves(width, measure)
            }
            Kind::Grafik => self.bars(width, measure),
            Kind::Karsilastir => self.columns(width, measure),
            Kind::Zaman => self.timeline(width, measure),
        };
        let bounds = steps.iter().flatten().map(Shape::bounds);
        let (top, bottom) = bounds.fold((f32::MAX, f32::MIN), |(top, bottom), b| {
            (top.min(b[1]), bottom.max(b[3]))
        });
        let title = wrapped(&self.baslik, (18., true, INK), width - 2. * PAD, measure);
        let head = if title.is_empty() {
            0.
        } else {
            tall(&title) + 14.
        };
        let down = PAD + head - top;
        for shape in steps.iter_mut().flatten() {
            let vertical = match shape.form {
                Form::Curve(_) => [1, 3, 5, 7].as_slice(),
                _ => &[1],
            };
            vertical.iter().for_each(|ix| shape.at[*ix] += down);
        }
        if !title.is_empty() {
            let at = [PAD, PAD, width - 2. * PAD, tall(&title)];
            let title = Shape::label("#", at, title);
            steps.iter_mut().for_each(|s| s.insert(0, title.clone()));
        }
        let grows = matches!(self.tur, Kind::Grafik);
        let intro = steps[0].iter().map(|shape| {
            let mut shape = shape.clone();
            match shape.form {
                Form::Box(_) if grows => shape.at[2] = 0.,
                Form::Curve(_) => shape.alpha = 0.,
                _ => {
                    shape.alpha = 0.;
                    shape.at[1] += 10.;
                }
            }
            shape
        });
        Scene {
            height: (bottom + down + PAD).ceil(),
            intro: intro.collect(),
            steps,
        }
    }

    fn art(&self, item: &Item) -> Option<Arc<Art>> {
        let name = item.simge.trim();
        if let Some(svg) = self.cizimler.get(name) {
            return Art::own(name, svg).map(Arc::new);
        }
        let icon = icons::find(name)?;
        let ink = match item.renk.as_str() {
            "" => icon.color().unwrap_or(INK),
            color => tone(color).1,
        };
        Some(Arc::new(Art {
            key: icon.key(),
            svg: icon.svg(),
            ratio: 1.,
            ink: Some(ink),
        }))
    }

    fn symbol(&self, item: &Item, size: f32, room: f32) -> Option<Line> {
        if let Some(art) = self.art(item) {
            let mut symbol = line("", (size * art.ratio).min(room), false, INK);
            symbol.art = Some(art);
            return Some(symbol);
        }
        let name = item.simge.trim();
        let emoji = !name.is_empty() && !name.chars().any(char::is_alphabetic);
        emoji.then(|| line(name, size * 0.85, false, INK))
    }

    fn words(item: &Item, room: f32, measure: Measure) -> Vec<Line> {
        let mut lines = wrapped(&item.ad, (NAME, true, INK), room, measure);
        lines.extend(wrapped(&item.note, (SMALL, false, FAINT), room, measure));
        lines
    }

    fn node(&self, item: &Item, room: f32, measure: Measure) -> Vec<Line> {
        let size = if item.ad.is_empty() { 36. } else { 26. };
        let symbol = self.symbol(item, size, room).into_iter();
        symbol.chain(Self::words(item, room, measure)).collect()
    }

    fn paint_node(item: &Item, lines: Vec<Line>, at: [f32; 4], lit: Option<&Lit>) -> Shape {
        let shines = lit.is_some_and(|lit| lit.names.contains(&item.id));
        let color = match item.renk.as_str() {
            "" if shines => "mavi",
            other => other,
        };
        let (fill, border) = tone(color);
        let form = match item.sekil.as_str() {
            "daire" => Form::Oval,
            "yazi" | "yazı" => Form::Text,
            _ => Form::Box(10.),
        };
        let bare = form == Form::Text;
        Shape {
            fill: if bare { CLEAR } else { fill },
            border: if bare { CLEAR } else { border },
            lines,
            alpha: match () {
                _ if item.gizli => 0.,
                _ if lit.is_some() && !shines => DIM,
                _ => 1.,
            },
            ..Shape::new(&item.id, form, at)
        }
    }

    fn flow(&self, width: f32, measure: Measure) -> Vec<Vec<Shape>> {
        let items: Vec<Vec<Item>> = (0..self.steps()).map(|step| self.items(step)).collect();
        let first = &items[0];
        let index: HashMap<&str, usize> = first
            .iter()
            .enumerate()
            .map(|(ix, i)| (i.id.as_str(), ix))
            .collect();
        let arrows = self.arrows();
        let links: Vec<(usize, usize)> = arrows
            .iter()
            .filter_map(|(a, b, _)| Some((*index.get(a.as_str())?, *index.get(b.as_str())?)))
            .collect();
        let layer = layers(first.len(), &links);
        let mut rows: Vec<Vec<usize>> = vec![Vec::new(); layer.iter().max().unwrap_or(&0) + 1];
        (0..first.len()).for_each(|ix| rows[layer[ix]].push(ix));
        tidy(&mut rows, &links, first);

        let labels = arrows.iter().map(|(.., l)| measure(l, SMALL, false));
        let widest_label = labels.fold(0., f32::max);
        let grouped = first.iter().any(|i| !i.grup.is_empty());
        let side = if grouped { 40. } else { 22. };
        let size = |room: f32| -> Vec<(f32, f32)> {
            let of = |ix: usize| {
                let all = items
                    .iter()
                    .map(|items| self.node(&items[ix], room, measure));
                all.fold((72., 44.), |(w, h): (f32, f32), lines| {
                    let wide = lines.iter().map(|l| match l.art {
                        Some(_) => l.size,
                        None => measure(&l.text, l.size, l.bold),
                    });
                    let wide = wide.fold(0., f32::max) + 28.;
                    (w.max(wide), h.max(tall(&lines) + 20.))
                })
            };
            (0..first.len()).map(of).collect()
        };
        let edge = if grouped { PAD + 14. } else { PAD };
        let around = links.iter().any(|(a, b)| layer[*b] != layer[*a] + 1);
        let gap = (widest_label + if widest_label > 0. { 60. } else { 0. }).clamp(52., 160.);
        let across = |sizes: &[(f32, f32)]| {
            let wide = |row: &Vec<usize>| row.iter().map(|ix| sizes[*ix].0).fold(0., f32::max);
            rows.iter().map(wide).sum::<f32>() + gap * (rows.len() - 1) as f32
        };
        let room = width - 2. * edge;
        let lying = [150., 110., 84.].into_iter().map(size);
        let lying = lying.into_iter().find(|sizes| across(sizes) <= room);
        let lying =
            lying.filter(|_| !self.yon.starts_with("asag") && !self.yon.starts_with("aşağ"));
        let mut at = vec![[0.; 4]; first.len()];
        let across_flow = lying.is_some();
        if let Some(sizes) = lying {
            let high = |row: &Vec<usize>| {
                row.iter().map(|ix| sizes[*ix].1).sum::<f32>() + side * (row.len() - 1) as f32
            };
            let highest = rows.iter().map(high).fold(0., f32::max);
            let mut x = edge + (room - across(&sizes)) / 2.;
            for row in &rows {
                let wide = row.iter().map(|ix| sizes[*ix].0).fold(0., f32::max);
                let mut y = (highest - high(row)) / 2.;
                for ix in row {
                    at[*ix] = [x, y, wide, sizes[*ix].1];
                    y += sizes[*ix].1 + side;
                }
                x += wide + gap;
            }
        } else {
            let edge = if around { edge + 34. } else { edge };
            let room = width - 2. * edge;
            let gap = if grouped { 62. } else { 46. };
            let mut y = 0.;
            for row in &rows {
                let count = row.len() as f32;
                let each = ((room - side * (count - 1.)) / count).max(40.);
                let sizes = size((each - 28.).clamp(24., 200.));
                let widths: Vec<f32> = row.iter().map(|ix| sizes[*ix].0.min(each)).collect();
                let high = row.iter().map(|ix| sizes[*ix].1).fold(0., f32::max);
                let total = widths.iter().sum::<f32>() + side * (count - 1.);
                let mut x = edge + (room - total) / 2.;
                for (ix, wide) in row.iter().zip(widths) {
                    at[*ix] = [x, y, wide, high];
                    x += wide + side;
                }
                y += high + gap;
            }
        }
        let frames = items.iter().enumerate().map(|(step, items)| {
            let lit = self.lit(step);
            let mut shapes = groups(items, &at);
            for (from, to, label) in &self.arrows_at(step) {
                let (Some(a), Some(b)) = (index.get(from.as_str()), index.get(to.as_str())) else {
                    continue;
                };
                let twin = links.contains(&(*b, *a)) && a != b;
                let next = layer[*b] == layer[*a] + 1;
                let curve = route(&at, (*a, *b), across_flow, next, twin);
                let hidden = items[*a].gizli || items[*b].gizli;
                arrow(
                    &mut shapes,
                    (from, to, label),
                    curve,
                    hidden,
                    lit.as_ref(),
                    measure,
                );
            }
            for (ix, item) in items.iter().enumerate() {
                let lines = self.node(item, at[ix][2] - 20., measure);
                shapes.push(Self::paint_node(item, lines, at[ix], lit.as_ref()));
            }
            shapes
        });
        frames.collect()
    }

    /// Coordinates are on a 100 x 56 sheet.
    fn stage(&self, width: f32, measure: Measure) -> Vec<Vec<Shape>> {
        let unit = (width - 2. * PAD) / 100.;
        let frame = |step: usize| {
            let items = self.items(step);
            let lit = self.lit(step);
            let bare = |item: &Item| match item.sekil.as_str() {
                "" => item.ad.is_empty() && self.art(item).is_some(),
                other => other.starts_with("yaz"),
            };
            let place = |item: &Item| {
                let (w, h) = (item.en.max(0.) * unit, item.boy.max(0.) * unit);
                let margin: f32 = if bare(item) { 0. } else { 20. };
                let room = match () {
                    _ if w > 0. => w - margin.min(12.),
                    _ if bare(item) => 60. * unit,
                    _ => 130.,
                };
                let room = room.max(24.);
                let words = Self::words(item, room, measure);
                let left = h - margin - tall(&words) - 4.;
                let size = match self.art(item) {
                    Some(art) if h > 0. => left.min(room / art.ratio),
                    Some(art) if w > 0. => {
                        (room / art.ratio).min(if words.is_empty() { f32::MAX } else { w * 0.5 })
                    }
                    _ if item.ad.is_empty() => 40.,
                    _ => 26.,
                };
                let symbol = self.symbol(item, size.max(14.), room);
                let lines: Vec<_> = symbol.into_iter().chain(words).collect();
                let wide = lines.iter().map(|l| match l.art {
                    Some(_) => l.size,
                    None => measure(&l.text, l.size, l.bold),
                });
                let wide = wide.fold(0., f32::max);
                let (mut w, mut h) = (w.max(wide + margin), h.max(tall(&lines) + margin));
                if item.sekil == "daire" {
                    (w, h) = (w.max(h), w.max(h));
                }
                let x = PAD + item.x * unit - w / 2.;
                let x = x.clamp(PAD, (width - PAD - w).max(PAD));
                (lines, [x, item.y.clamp(0., 56.) * unit - h / 2., w, h])
            };
            let placed: Vec<_> = items.iter().map(place).collect();
            let mut shapes = Vec::new();
            for (from, to, label) in &self.arrows_at(step) {
                let find = |id: &str| items.iter().position(|i| i.id == id);
                let (Some(a), Some(b)) = (find(from), find(to)) else {
                    continue;
                };
                let curve = straight(placed[a].1, placed[b].1);
                let hidden = items[a].gizli || items[b].gizli;
                arrow(
                    &mut shapes,
                    (from, to, label),
                    curve,
                    hidden,
                    lit.as_ref(),
                    measure,
                );
            }
            let mut ground = 0;
            for (item, (lines, at)) in items.iter().zip(placed) {
                let mut shape = Self::paint_node(item, lines, at, lit.as_ref());
                if bare(item) {
                    (shape.form, shape.fill, shape.border) = (Form::Text, CLEAR, CLEAR);
                    shape.centered = true;
                }
                if at[2] > width * 0.7 && shape.form == Form::Text {
                    shape.alpha = if item.gizli { 0. } else { 1. };
                    shapes.insert(ground, shape);
                    ground += 1;
                } else {
                    shapes.push(shape);
                }
            }
            shapes
        };
        (0..self.steps()).map(frame).collect()
    }

    fn number(&self, value: f64) -> String {
        let text = match value.fract().abs() < 0.005 {
            true => format!("{value:.0}"),
            false => format!("{value:.1}").replace('.', ","),
        };
        match self.birim.as_str() {
            "" => text,
            "%" => format!("%{text}"),
            unit => format!("{text} {unit}"),
        }
    }

    fn bars(&self, width: f32, measure: Measure) -> Vec<Vec<Shape>> {
        let mut now = pairs(&self.degerler);
        let mut frames = Vec::new();
        for step in 0..self.steps() {
            let new = self.adimlar.get(step).map(|s| pairs(&s.degerler));
            for (name, value) in new.unwrap_or_default() {
                match now.iter_mut().find(|(n, _)| *n == name) {
                    Some(old) => old.1 = value,
                    None => now.push((name, value)),
                }
            }
            frames.push(now.clone());
        }
        let all = || frames.iter().flatten();
        let most = all()
            .map(|(_, v)| v.abs())
            .fold(f64::MIN_POSITIVE, f64::max);
        let names = all()
            .map(|(n, _)| measure(n, NAME, false))
            .fold(0., f32::max);
        let names = names.min(width * 0.35);
        let values = all().map(|(_, v)| measure(&self.number(*v), NAME, true));
        let values = values.fold(0., f32::max);
        let left = PAD + names + 14.;
        let room = (width - PAD - values - 10. - left).max(20.);
        let frame = |(step, bars): (usize, &Vec<(String, f64)>)| {
            let lit = self.lit(step);
            let mut shapes = Vec::new();
            for (ix, (name, value)) in bars.iter().enumerate() {
                let y = ix as f32 * 38.;
                let shines = lit.as_ref().is_none_or(|l| l.names.contains(name));
                let alpha = if shines { 1. } else { DIM };
                let wide = ((value.abs() / most) as f32 * room).max(3.);
                let (_, color) = tone(if *value < 0. { "kirmizi" } else { "mavi" });
                let label = wrap(name, NAME, false, names + 1., measure).swap_remove(0);
                let text = [PAD, y + 4., names, row(NAME)];
                shapes.push(Shape {
                    alpha,
                    ..Shape::label(
                        format!("n:{name}"),
                        text,
                        vec![line(label, NAME, false, INK)],
                    )
                });
                shapes.push(Shape {
                    fill: color,
                    alpha,
                    ..Shape::new(format!("b:{name}"), Form::Box(6.), [left, y, wide, 28.])
                });
                let value = vec![line(self.number(*value), NAME, true, INK)];
                let at = [left + wide + 10., y + 4., values, row(NAME)];
                shapes.push(Shape {
                    alpha,
                    ..Shape::label(format!("v:{name}"), at, value)
                });
            }
            shapes
        };
        frames.iter().enumerate().map(frame).collect()
    }

    fn curves(&self, width: f32, measure: Measure) -> Vec<Vec<Shape>> {
        let single = pairs(&self.degerler);
        let mut names: Vec<String> = self.etiketler.iter().map(plain).collect();
        let mut series = self.seriler.clone();
        if series.is_empty() {
            names = single.iter().map(|(n, _)| n.clone()).collect();
            series.push(Series {
                ad: String::new(),
                degerler: single.iter().map(|(_, v)| *v).collect(),
            });
        }
        series.truncate(SERIES.len());
        let all = || series.iter().flat_map(|s| s.degerler.iter().copied());
        let top = all().fold(f64::MIN, f64::max);
        let low = all().fold(f64::MAX, f64::min).min(0.);
        let span = if top > low { top - low } else { 1. };
        let marks = [top, low].map(|v| self.number(v));
        let marked = marks
            .iter()
            .map(|m| measure(m, SMALL, false))
            .fold(0., f32::max);
        let ends = series.iter().map(|s| {
            let last = s
                .degerler
                .last()
                .map(|v| self.number(*v))
                .unwrap_or_default();
            [s.ad.as_str(), &last].join(" ").trim().to_string()
        });
        let ends: Vec<String> = ends.collect();
        let ended = ends
            .iter()
            .map(|e| measure(e, SMALL, true))
            .fold(0., f32::max);
        let (left, high) = (PAD + marked + 12., 190.);
        let right = (width - PAD - ended - 12.).max(left + 40.);
        let count = series.iter().map(|s| s.degerler.len()).max().unwrap_or(0);
        let x = |ix: usize| left + (right - left) * ix as f32 / (count.max(2) - 1) as f32;
        let y = |value: f64| high - ((value - low) / span) as f32 * high;
        let rule = |id: &str, y: f32| Shape {
            at: [left, y, left, y, right, y, right, y],
            border: [0.3, 0.33, 0.4, 0.5],
            ..Shape::new(id, Form::Curve(false), [0.; 4])
        };
        let frame = |step: usize| {
            let lit = self.lit(step);
            let mut shapes = vec![rule("top", 0.), rule("low", high)];
            for (ix, mark) in marks.iter().enumerate() {
                let at = [PAD, ix as f32 * high - 8., marked, row(SMALL)];
                let text = vec![line(mark, SMALL, false, FAINT)];
                shapes.push(Shape::label(format!("m:{ix}"), at, text));
            }
            let widest = names
                .iter()
                .map(|n| measure(n, SMALL, false))
                .fold(0., f32::max);
            let every = ((widest + 14.) * count as f32 / (right - left))
                .ceil()
                .max(1.) as usize;
            for (ix, name) in names.iter().enumerate().take(count).step_by(every) {
                let shines = lit.as_ref().is_none_or(|l| l.names.contains(name));
                let at = [x(ix) - widest / 2., high + 10., widest, row(SMALL)];
                shapes.push(Shape {
                    lines: vec![line(name, SMALL, false, if shines { INK } else { FAINT })],
                    ..Shape::new(format!("n:{ix}"), Form::Text, at)
                });
            }
            let mut taken: Vec<f32> = Vec::new();
            for (s, one) in series.iter().enumerate() {
                let (_, color) = tone(SERIES[s]);
                let shines = lit.as_ref().is_none_or(|l| {
                    l.names.contains(&one.ad) || names.iter().any(|n| l.names.contains(n))
                });
                let alpha = if shines { 1. } else { DIM };
                for (ix, pair) in one.degerler.windows(2).enumerate() {
                    let (a, b) = ((x(ix), y(pair[0])), (x(ix + 1), y(pair[1])));
                    shapes.push(Shape {
                        at: [a.0, a.1, a.0, a.1, b.0, b.1, b.0, b.1],
                        border: color,
                        alpha,
                        ..Shape::new(format!("s:{s}:{ix}"), Form::Curve(false), [0.; 4])
                    });
                }
                for (ix, value) in one.degerler.iter().enumerate() {
                    let singled = lit.as_ref().zip(names.get(ix));
                    let singled = singled.is_some_and(|(l, n)| l.names.contains(n));
                    let size = if singled { 12. } else { 7. };
                    let at = [x(ix) - size / 2., y(*value) - size / 2., size, size];
                    shapes.push(Shape {
                        fill: color,
                        alpha,
                        ..Shape::new(format!("p:{s}:{ix}"), Form::Oval, at)
                    });
                }
                if let Some(value) = one.degerler.last() {
                    let mut end = y(*value) - 8.;
                    while let Some(other) = taken.iter().find(|t| (**t - end).abs() < 16.) {
                        end = other + 16.;
                    }
                    taken.push(end);
                    let at = [x(one.degerler.len() - 1) + 12., end, ended, row(SMALL)];
                    shapes.push(Shape {
                        alpha,
                        ..Shape::label(
                            format!("e:{s}"),
                            at,
                            vec![line(&ends[s], SMALL, true, color)],
                        )
                    });
                }
            }
            shapes
        };
        (0..self.steps()).map(frame).collect()
    }

    fn columns(&self, width: f32, measure: Measure) -> Vec<Vec<Shape>> {
        let count = self.items(0).len();
        let beside = ((width - 2. * PAD + 14.) / 184.)
            .floor()
            .clamp(1., count as f32) as usize;
        let wide = (width - 2. * PAD - 14. * (beside - 1) as f32) / beside as f32;
        let text = |item: &Item| {
            let mut lines = self.node(item, wide - 32., measure);
            lines
                .iter_mut()
                .filter(|l| l.bold)
                .for_each(|l| l.size = 16.);
            for point in &item.maddeler {
                let (mark, rest) = match point.trim() {
                    p if p.starts_with('+') => ("✓", &p[1..]),
                    p if p.starts_with('-') => ("✕", &p[1..]),
                    p => ("•", p),
                };
                let point = format!("{mark} {}", rest.trim());
                lines.push(line("", 6., false, INK));
                lines.extend(wrapped(&point, (NAME, false, INK), wide - 32., measure));
            }
            lines
        };
        let frame = |step: usize| {
            let items = self.items(step);
            let lit = self.lit(step);
            let texts: Vec<Vec<Line>> = items.iter().map(text).collect();
            let mut shapes = Vec::new();
            let mut y = 0.;
            for (items, texts) in items.chunks(beside).zip(texts.chunks(beside)) {
                let high = texts.iter().map(|t| tall(t)).fold(0., f32::max) + 32.;
                for (ix, (item, lines)) in items.iter().zip(texts).enumerate() {
                    let at = [PAD + ix as f32 * (wide + 14.), y, wide, high];
                    let mut card = Self::paint_node(item, lines.clone(), at, lit.as_ref());
                    card.form = Form::Box(12.);
                    card.centered = false;
                    shapes.push(card);
                }
                y += high + 14.;
            }
            shapes
        };
        (0..self.steps()).map(frame).collect()
    }

    fn timeline(&self, width: f32, measure: Measure) -> Vec<Vec<Shape>> {
        let frame = |step: usize| {
            let items = self.items(step);
            let lit = self.lit(step);
            let times = items.iter().map(|i| measure(&i.zaman, NAME, true));
            let times = times.fold(0., f32::max).min(width * 0.3);
            let (axis, left) = (PAD + times + 26., PAD + times + 54.);
            let mut shapes = Vec::new();
            let mut y = 0.;
            let mut before: Option<f32> = None;
            for item in &items {
                let lines = Self::words(item, width - PAD - left, measure);
                let symbol = self.symbol(item, 18., 18.);
                let radius = if symbol.is_some() { 16. } else { 6. };
                let high = tall(&lines).max(row(NAME)) + if symbol.is_some() { 12. } else { 0. };
                let shines = lit.as_ref().is_none_or(|l| l.names.contains(&item.id));
                let alpha = if shines { 1. } else { DIM };
                let (_, color) = tone(if item.renk.is_empty() {
                    "mavi"
                } else {
                    &item.renk
                });
                let middle = y + row(NAME) / 2.;
                if let Some(before) = before {
                    let (from, to) = (before + 4., middle - radius - 4.);
                    shapes.push(Shape {
                        at: [axis, from, axis, from, axis, to, axis, to],
                        border: QUIET,
                        ..Shape::new(format!("l:{}", item.id), Form::Curve(false), [0.; 4])
                    });
                }
                before = Some(middle + radius);
                shapes.push(Shape {
                    fill: if symbol.is_some() {
                        tone(&item.renk).0
                    } else {
                        color
                    },
                    border: color,
                    lines: symbol.into_iter().collect(),
                    alpha,
                    ..Shape::new(
                        format!("d:{}", item.id),
                        Form::Oval,
                        [axis - radius, middle - radius, radius * 2., radius * 2.],
                    )
                });
                let time = wrap(&item.zaman, NAME, true, times + 1., measure).swap_remove(0);
                let time = vec![line(time, NAME, true, color)];
                shapes.push(Shape {
                    alpha,
                    ..Shape::label(format!("t:{}", item.id), [PAD, y, times, high], time)
                });
                let at = [left, y, width - PAD - left, high];
                shapes.push(Shape {
                    alpha,
                    ..Shape::label(&item.id, at, lines)
                });
                y += high + 18.;
            }
            shapes
        };
        (0..self.steps()).map(frame).collect()
    }
}

fn layers(count: usize, links: &[(usize, usize)]) -> Vec<usize> {
    fn visit(at: usize, links: &[(usize, usize)], seen: &mut [u8], back: &mut BTreeSet<usize>) {
        seen[at] = 1;
        for (ix, (from, to)) in links.iter().enumerate() {
            if *from == at {
                match seen[*to] {
                    0 => visit(*to, links, seen, back),
                    1 => {
                        back.insert(ix);
                    }
                    _ => {}
                }
            }
        }
        seen[at] = 2;
    }
    let (mut seen, mut back) = (vec![0; count], BTreeSet::new());
    let starts = |ix: &usize| links.iter().all(|(_, to)| to != ix);
    for ix in (0..count).filter(starts).chain(0..count) {
        if seen[ix] == 0 {
            visit(ix, links, &mut seen, &mut back);
        }
    }
    let mut layer = vec![0; count];
    for _ in 0..count {
        for (ix, (from, to)) in links.iter().enumerate() {
            if !back.contains(&ix) {
                layer[*to] = layer[*to].max(layer[*from] + 1);
            }
        }
    }
    layer
}

fn tidy(rows: &mut [Vec<usize>], links: &[(usize, usize)], items: &[Item]) {
    let mut place: HashMap<usize, f32> = HashMap::new();
    for row in rows {
        let near = |ix: usize| {
            let from = links.iter().filter(|(_, to)| *to == ix);
            let from: Vec<f32> = from.filter_map(|(a, _)| place.get(a).copied()).collect();
            match from.len() {
                0 => 0.5,
                count => from.iter().sum::<f32>() / count as f32,
            }
        };
        let mut keyed: Vec<_> = row.iter().map(|ix| (near(*ix), *ix)).collect();
        keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
        let order: Vec<&str> = keyed
            .iter()
            .map(|(_, ix)| items[*ix].grup.as_str())
            .collect();
        let group = |ix: usize| order.iter().position(|g| *g == items[ix].grup);
        let mut sorted: Vec<usize> = keyed.iter().map(|(_, ix)| *ix).collect();
        sorted.sort_by_key(|ix| group(*ix));
        *row = sorted;
        let count = row.len() as f32;
        for (at, ix) in row.iter().enumerate() {
            place.insert(*ix, (at as f32 + 0.5) / count);
        }
    }
}

fn groups(items: &[Item], at: &[[f32; 4]]) -> Vec<Shape> {
    let names: BTreeSet<&str> = items.iter().map(|i| i.grup.as_str()).collect();
    let mut shapes = Vec::new();
    for name in names.into_iter().filter(|name| !name.is_empty()) {
        let members = items.iter().zip(at).filter(|(i, _)| i.grup == name);
        let area = members.fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, (_, a)| {
            [
                b[0].min(a[0] - 14.),
                b[1].min(a[1] - 30.),
                b[2].max(a[0] + a[2] + 14.),
                b[3].max(a[1] + a[3] + 14.),
            ]
        });
        let inside = |a: &[f32; 4]| {
            a[0] < area[2] && a[0] + a[2] > area[0] && a[1] < area[3] && a[1] + a[3] > area[1]
        };
        if items
            .iter()
            .zip(at)
            .any(|(i, a)| i.grup != name && inside(a))
        {
            continue;
        }
        let around = [area[0], area[1], area[2] - area[0], area[3] - area[1]];
        shapes.push(Shape {
            fill: [1., 1., 1., 0.03],
            border: [0.3, 0.33, 0.4, 0.8],
            ..Shape::new(format!("g:{name}"), Form::Box(12.), around)
        });
        let label = [area[0] + 12., area[1] + 7., around[2] - 24., row(SMALL)];
        let text = vec![line(name, SMALL, false, FAINT)];
        shapes.push(Shape::label(format!("h:{name}"), label, text));
    }
    shapes
}

fn straight(a: [f32; 4], b: [f32; 4]) -> [f32; 8] {
    let middle = |r: [f32; 4]| (r[0] + r[2] / 2., r[1] + r[3] / 2.);
    let ((ax, ay), (bx, by)) = (middle(a), middle(b));
    let (dx, dy) = (bx - ax, by - ay);
    let edge = |r: [f32; 4]| {
        let x = if dx == 0. {
            f32::MAX
        } else {
            (r[2] / 2. + 5.) / dx.abs()
        };
        let y = if dy == 0. {
            f32::MAX
        } else {
            (r[3] / 2. + 5.) / dy.abs()
        };
        x.min(y).min(0.5)
    };
    let (s, e) = (edge(a), 1. - edge(b));
    let at = |t: f32| (ax + dx * t, ay + dy * t);
    let points = [s, s + (e - s) / 3., s + (e - s) * 2. / 3., e].map(at);
    std::array::from_fn(|ix| match ix % 2 {
        0 => points[ix / 2].0,
        _ => points[ix / 2].1,
    })
}

fn route(
    at: &[[f32; 4]],
    (a, b): (usize, usize),
    across: bool,
    next: bool,
    twin: bool,
) -> [f32; 8] {
    // Computed left to right; vertical flows are transposed.
    let turn = |r: [f32; 4]| match across {
        true => r,
        false => [r[1], r[0], r[3], r[2]],
    };
    let (from, to) = (turn(at[a]), turn(at[b]));
    let shift = if twin { 8. } else { 0. };
    let curve = if next {
        let (x1, y1) = (from[0] + from[2] + 4., from[1] + from[3] / 2. - shift);
        let (x2, y2) = (to[0] - 5., to[1] + to[3] / 2. - shift);
        let middle = (x1 + x2) / 2.;
        [x1, y1, middle, y1, middle, y2, x2, y2]
    } else if a == b {
        let (x, y) = (from[0] + from[2] / 2., from[1] - 4.);
        [x - 14., y, x - 26., y - 40., x + 26., y - 40., x + 14., y]
    } else if from[0] == to[0] && at.iter().all(|r| !stands_between(turn(*r), from, to)) {
        let down = from[1] < to[1];
        let x = from[0] + from[2].min(to[2]) / 2. + if down { shift } else { -shift };
        let (y1, y2) = match down {
            true => (from[1] + from[3] + 4., to[1] - 5.),
            false => (from[1] - 4., to[1] + to[3] + 5.),
        };
        let third = (y2 - y1) / 3.;
        [x, y1, x, y1 + third, x, y2 - third, x, y2]
    } else {
        let forward = from[0] < to[0];
        let (left, right) = (from[0].min(to[0]), (from[0] + from[2]).max(to[0] + to[2]));
        let passed = at.iter().map(|r| turn(*r));
        let passed = passed.filter(|r| r[0] < right && r[0] + r[2] > left);
        let (x1, x2) = (from[0] + from[2] / 2., to[0] + to[2] / 2.);
        let (y1, y2, far) = match forward {
            true => (
                from[1] - 4.,
                to[1] - 5.,
                passed.map(|r| r[1]).fold(f32::MAX, f32::min) - 38.,
            ),
            false => (
                from[1] + from[3] + 4.,
                to[1] + to[3] + 5.,
                passed.map(|r| r[1] + r[3]).fold(f32::MIN, f32::max) + 38.,
            ),
        };
        [x1, y1, x1, far, x2, far, x2, y2]
    };
    match across {
        true => curve,
        false => std::array::from_fn(|ix| curve[ix ^ 1]),
    }
}

fn stands_between(r: [f32; 4], a: [f32; 4], b: [f32; 4]) -> bool {
    let (top, bottom) = (a[1].min(b[1]), a[1].max(b[1]));
    r[0] == a[0] && r[1] > top && r[1] < bottom
}

fn arrow(
    shapes: &mut Vec<Shape>,
    (from, to, label): (&str, &str, &str),
    at: [f32; 8],
    hidden: bool,
    lit: Option<&Lit>,
    measure: Measure,
) {
    let shines = lit.is_none_or(|lit| lit.has_arrow(from, to));
    let alpha = match () {
        _ if hidden => 0.,
        _ if shines => 1.,
        _ => DIM,
    };
    let singled = lit.is_some() && shines;
    let curve = Shape {
        at,
        border: if singled {
            tone("mavi").1
        } else {
            [0.62, 0.65, 0.71, 1.]
        },
        alpha,
        flows: shines && !hidden,
        ..Shape::new(format!("{from}>{to}"), Form::Curve(true), [0.; 4])
    };
    let (x, y) = curve.along(0.5);
    shapes.push(curve);
    if !label.trim().is_empty() {
        let (w, h) = (measure(label, SMALL, false) + 10., row(SMALL) + 2.);
        shapes.push(Shape {
            fill: PAPER,
            lines: vec![line(label, SMALL, false, INK)],
            alpha,
            ..Shape::new(
                format!("{from}>{to}:"),
                Form::Box(4.),
                [x - w / 2., y - h / 2., w, h],
            )
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measure(text: &str, size: f32, _: bool) -> f32 {
        text.chars().count() as f32 * size * 0.55
    }

    fn scene(source: &str, width: f32) -> Scene {
        Spec::read(source).unwrap().lay_out(width, &measure)
    }

    fn overlap(a: &Shape, b: &Shape) -> bool {
        let (a, b) = (a.bounds(), b.bounds());
        a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
    }

    #[test]
    fn an_answer_is_cut_at_its_figures() {
        let text = "önce\n```cizim\n{}\n```\nsonra\n```rust\nlet a;\n```\n";
        let parts = split(text, false);
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[0], Part::Text("önce\n"));
        assert_eq!(parts[1], Part::Figure("{}\n"));
        assert_eq!(parts[2], Part::Text("sonra\n```rust\nlet a;\n```\n"));
        let told =
            plain_text("bak\n```cizim\n{\"tur\":\"grafik\",\"degerler\":[[\"a\",2]]}\n```\nson");
        assert_eq!(told, "bak\n\na: 2\n\nson");
        assert_eq!(split("a\n```ciz", true), [Part::Text("a\n")]);
        assert_eq!(split("a\n```secenek\nEv", true), [Part::Text("a\n")]);
        let asked = "Alayım mı?\n```secenek\n- Evet\nHayır\n```";
        let one = super::asked(asked);
        assert_eq!(one[0].question, "Alayım mı?");
        assert_eq!(one[0].choices, ["Evet", "Hayır"]);
        assert!(super::asked(&format!("{asked}\n\nAldım.")).is_empty());
        let growing = split("a\n```cizim\n{\"tur", true);
        assert_eq!(growing, [Part::Text("a\n"), Part::Unfinished]);
    }

    #[test]
    fn questions_written_as_numbered_lists_can_be_answered() {
        let text = "\nHangi dil?\n- [1] (Recommended) C (kurulu)\n- [2] Rust\n\nKurayım mı?\n\n- [1] Evet\n- [2] Hayır\n";
        let asked = asked(text);
        assert_eq!(asked.len(), 2);
        assert_eq!(asked[0].question, "Hangi dil?");
        assert_eq!(asked[0].choices, ["C (kurulu) (Önerilen)", "Rust"]);
        assert_eq!(asked[1].choices, ["Evet", "Hayır"]);
        for text in [
            "Kaynaklar\n- [1] a\n- [2] b",
            "Ne var?\n- [1] a\n- [2] b\n\nHepsi bu.",
            "Ne var?\n- [x] a\n- [ ] b",
        ] {
            assert_eq!(split(text, false), [Part::Text(text)]);
            assert!(super::asked(text).is_empty());
        }
    }

    #[test]
    fn the_guides_examples_fit_wide_and_narrow() {
        let guide = crate::texts::to_model::DRAWING_GUIDE;
        let figures: Vec<_> = split(guide, false)
            .into_iter()
            .filter_map(|part| match part {
                Part::Figure(source) => Some(source),
                _ => None,
            })
            .collect();
        assert_eq!(figures.len(), 6);
        for source in figures {
            for width in [320., 520., 780., 1100.] {
                let scene = scene(source, width);
                for shape in scene.steps.iter().flatten() {
                    let b = shape.bounds();
                    let inside = b[0] >= 0. && b[1] >= 0. && b[2] <= width && b[3] <= scene.height;
                    assert!(inside, "{width}: {} {b:?} {}", shape.id, scene.height);
                }
            }
        }
    }

    #[test]
    fn boxes_of_a_flow_do_not_touch_and_light_up_in_turn() {
        let source = r#"{"tur":"akis","parcalar":[{"id":"a","ad":"Kullanıcı"},{"id":"b","ad":"Yük dengeleyici"},
            {"id":"c","ad":"Pod 1"},{"id":"d","ad":"Pod 2"},{"id":"e","ad":"Veritabanı"}],
            "oklar":[["a","b"],["b","c"],["b","d"],["c","e","sorgu"],["d","e"],["e","a"]],
            "adimlar":[{"anlat":"İstek gelir","yak":["a>b"]},{"anlat":"Pod düşer","yak":["d"],"degis":{"d":{"renk":"kirmizi","not":"düştü"}}}]}"#;
        for width in [320., 780.] {
            let scene = scene(source, width);
            let nodes = |step: usize| -> Vec<&Shape> {
                let ids = ["a", "b", "c", "d", "e"];
                let steps = scene.steps[step].iter();
                steps.filter(|s| ids.contains(&s.id.as_str())).collect()
            };
            let first = nodes(0);
            for (ix, a) in first.iter().enumerate() {
                for b in &first[ix + 1..] {
                    assert!(!overlap(a, b), "{width}: {} {}", a.id, b.id);
                }
            }
            assert_eq!((first[0].alpha, first[3].alpha), (1., DIM));
            let second = nodes(1);
            assert_eq!(second[3].border, tone("kirmizi").1);
            assert_eq!(second[3].at, first[3].at);
            let flowing: Vec<_> = scene.steps[0].iter().filter(|s| s.flows).collect();
            assert_eq!(flowing.len(), 1);
        }
    }

    #[test]
    fn a_pair_that_talks_twice_says_each_thing_in_turn() {
        let source = r#"{"tur":"akis","parcalar":[{"id":"a"},{"id":"b"}],"oklar":[["a","b","SYN"],["b","a","SYN-ACK"],["a","b","ACK"]],
            "adimlar":[{"yak":["a>b"]},{"yak":["b>a"]},{"yak":["a>b"]}]}"#;
        let scene = scene(source, 640.);
        let said = scene.steps.iter().map(|shapes| {
            let labels = shapes.iter().filter(|s| s.id == "a>b:");
            labels.map(|s| s.lines[0].text.as_str()).collect::<Vec<_>>()
        });
        assert_eq!(said.collect::<Vec<_>>(), [["SYN"], ["SYN"], ["ACK"]]);
    }

    #[test]
    fn the_agents_own_drawing_is_used_and_a_foreign_one_is_not() {
        let art = Art::own(
            "a",
            "<svg viewBox='0 0 40 20'><path stroke='currentColor' d='M0 0'/></svg>",
        )
        .unwrap();
        assert_eq!((art.ratio, art.ink), (2., None));
        assert!(art.svg.contains("xmlns=") && !art.svg.contains("currentColor"));
        for bad in [
            "<svg viewBox='0 0 9 9'><image href='/etc/hosts'/></svg>",
            "<svg><rect/></svg>",
            "<svg viewBox='0 0 9 0'/>",
            "kutu",
        ] {
            assert!(Art::own("a", bad).is_none(), "{bad}");
        }
        let source = r#"{"tur":"sahne","cizimler":{"su":"<svg viewBox='0 0 40 20'><rect width='9' height='9'/></svg>"},
            "parcalar":[{"id":"a","simge":"su","x":50,"y":20,"en":40},{"id":"b","ad":"Sunucu","simge":"server","x":20,"y":40},{"id":"c","ad":"X","simge":"yokboyle","x":80,"y":40}]}"#;
        let scene = scene(source, 640.);
        let of = |id: &str| scene.steps[0].iter().find(|s| s.id == id).unwrap();
        assert_eq!((of("a").form, of("a").lines[0].size), (Form::Text, 240.));
        assert_eq!(of("b").lines.len(), 2);
        assert_eq!(of("c").lines.len(), 1);
    }

    #[test]
    fn shapes_slide_and_new_ones_fade_in() {
        let source = r#"{"tur":"sahne","parcalar":[{"id":"top","sekil":"daire","x":10,"y":20},{"id":"not","ad":"geldi","sekil":"yazi","x":80,"y":40,"gizli":true}],
            "adimlar":[{"anlat":"dur"},{"anlat":"git","degis":{"top":{"x":90},"not":{"gizli":false}}}]}"#;
        let scene = scene(source, 640.);
        let half = between(&scene.steps[0], &scene.steps[1], 0.5);
        let ball = |shapes: &[Shape]| shapes.iter().find(|s| s.id == "top").unwrap().at[0];
        let (from, to) = (ball(&scene.steps[0]), ball(&scene.steps[1]));
        assert!((ball(&half) - (from + to) / 2.).abs() < 0.1 && to > from + 300.);
        assert_eq!(half.iter().find(|s| s.id == "not").unwrap().alpha, 0.5);
    }

    #[test]
    fn odd_input_is_refused_or_survived() {
        assert!(Spec::read("{").is_err());
        assert!(Spec::read(r#"{"tur":"akis","parcalar":[]}"#).is_err());
        assert!(Spec::read(r#"{"tur":"grafik"}"#).is_err());
        assert!(Spec::read(r#"{"tur":"grafik","seriler":[{"degerler":[]}]}"#).is_err());
        for source in [
            r#"{"tur":"akis","parcalar":[{"id":1,"ad":2},{"ad":"b"}],"oklar":[["1","yok"],["1","1"],["1"],["b","1"],["1","b"]]}"#,
            r#"{"tur":"grafik","degerler":[["a",0],["b",-3]]}"#,
            r#"{"tur":"grafik","bicim":"cizgi","degerler":[["a",5]]}"#,
            r#"{"tur":"zaman","parcalar":[{"zaman":2024,"ad":"çok uzun bir kelime: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}]}"#,
            r#"{"tur":"sahne","parcalar":[{"id":"a","x":-50,"y":900,"en":500}]}"#,
        ] {
            let scene = scene(source, 300.);
            let numbers = scene.steps.iter().flatten().flat_map(|s| s.at);
            assert!(
                scene.height.is_finite() && numbers.into_iter().all(f32::is_finite),
                "{source}"
            );
        }
    }
}
