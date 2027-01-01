use super::*;
use std::ops::Range;

#[path = "text_boxes.rs"]
mod text_boxes;
use text_boxes::extra_fonts;
pub use text_boxes::{TextBox, TYPEFACES};

type Matrix = [f32; 6];
const UNIT: Matrix = [1., 0., 0., 1., 0., 0.];
fn shift(m: Matrix, x: f32, y: f32) -> Matrix {
    mul_ctm([1., 0., 0., 1., x, y], m)
}
fn bounds(m: Matrix, x: f32, y: f32, w: f32, h: f32) -> [f32; 4] {
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for i in [x, x + w] {
        for j in [y, y + h] {
            let [_, _, _, _, u, v] = shift(m, i, j);
            b = [b[0].min(u), b[1].min(v), b[2].max(u), b[3].max(v)];
        }
    }
    b
}
#[derive(Clone)]
struct State {
    ink: [u8; 3],
    mode: i32,
    ctm: Matrix,
    font: Vec<u8>,
    size: f32,
    leading: f32,
    scale: f32,
    rise: f32,
    cs: f32,
    ws: f32,
}
struct Glyph {
    text: Range<usize>,
    part: usize,
    adjustment: f32,
    bytes: Range<usize>,
    rect: [f32; 4],
}
struct Run {
    matrix: Matrix,
    advance: f32,
    state: State,
    page: usize,
    id: ObjectId,
    op: usize,
    font: Vec<u8>,
    text: String,
    glyphs: Vec<Glyph>,
    geo: PageGeometry,
}
pub struct Index {
    doc: Arc<Document>,
    patch: Option<(ObjectId, Vec<u8>)>,
    runs: Vec<Run>,
    pages: usize,
}
#[derive(Clone)]
pub struct Hit {
    pub page: usize,
    pub visual: [f32; 4],
    raw: [f32; 4],
    run: usize,
    range: Range<usize>,
}
#[derive(Clone)]
pub struct Change {
    pub hit: Hit,
    pub replacement: Option<String>,
}

// Standard PDF font advances in 1/1000 em for printable ASCII.
// Measured with reportlab.pdfbase.pdfmetrics.stringWidth at 1000 pt.
fn standard_width(name: &[u8], ch: &str) -> Option<f32> {
    if name.starts_with(b"Courier") {
        return Some(600.);
    }
    if ch.len() != 1 {
        return None;
    }
    let ix = ch.as_bytes()[0].checked_sub(32)? as usize;
    let widths: &[u16; 95] = match name {
        b"Helvetica" | b"Helvetica-Oblique" => &[
            278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556,
            556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667,
            667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722,
            667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500,
            556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278,
            556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
        ],
        b"Helvetica-Bold" | b"Helvetica-BoldOblique" => &[
            278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278, 556,
            556, 556, 556, 556, 556, 556, 556, 556, 556, 333, 333, 584, 584, 584, 611, 975, 722,
            722, 722, 722, 667, 611, 778, 722, 278, 556, 722, 611, 833, 722, 778, 667, 778, 722,
            667, 611, 722, 667, 944, 667, 667, 611, 333, 278, 333, 584, 556, 333, 556, 611, 556,
            611, 556, 333, 611, 611, 278, 278, 556, 278, 889, 611, 611, 611, 611, 389, 556, 333,
            611, 556, 778, 556, 556, 500, 389, 280, 389, 584,
        ],
        b"Times-Roman" => &[
            250, 333, 408, 500, 500, 833, 778, 180, 333, 333, 500, 564, 250, 333, 250, 278, 500,
            500, 500, 500, 500, 500, 500, 500, 500, 500, 278, 278, 564, 564, 564, 444, 921, 722,
            667, 667, 722, 611, 556, 722, 722, 333, 389, 722, 611, 889, 722, 722, 556, 722, 667,
            556, 611, 722, 722, 944, 722, 722, 611, 333, 278, 333, 469, 500, 333, 444, 500, 444,
            500, 444, 333, 500, 500, 278, 278, 500, 278, 778, 500, 500, 500, 500, 333, 389, 278,
            500, 500, 722, 500, 500, 444, 480, 200, 480, 541,
        ],
        b"Times-Italic" => &[
            250, 333, 420, 500, 500, 833, 778, 214, 333, 333, 500, 675, 250, 333, 250, 278, 500,
            500, 500, 500, 500, 500, 500, 500, 500, 500, 333, 333, 675, 675, 675, 500, 920, 611,
            611, 667, 722, 611, 611, 722, 722, 333, 444, 667, 556, 833, 667, 722, 611, 722, 611,
            500, 556, 722, 611, 833, 611, 556, 556, 389, 278, 389, 422, 500, 333, 500, 500, 444,
            500, 444, 278, 500, 500, 278, 278, 444, 278, 722, 500, 500, 500, 500, 389, 389, 278,
            500, 444, 667, 444, 444, 389, 400, 275, 400, 541,
        ],
        b"Times-Bold" => &[
            250, 333, 555, 500, 500, 1000, 833, 278, 333, 333, 500, 570, 250, 333, 250, 278, 500,
            500, 500, 500, 500, 500, 500, 500, 500, 500, 333, 333, 570, 570, 570, 500, 930, 722,
            667, 722, 722, 667, 611, 778, 778, 389, 500, 778, 667, 944, 722, 778, 611, 778, 722,
            556, 667, 722, 722, 1000, 722, 722, 667, 333, 278, 333, 581, 500, 333, 500, 556, 444,
            556, 444, 333, 500, 556, 278, 333, 556, 278, 833, 556, 500, 556, 556, 444, 389, 333,
            556, 500, 722, 500, 500, 444, 394, 220, 394, 520,
        ],
        b"Times-BoldItalic" => &[
            250, 389, 555, 500, 500, 833, 778, 278, 333, 333, 500, 570, 250, 333, 250, 278, 500,
            500, 500, 500, 500, 500, 500, 500, 500, 500, 333, 333, 570, 570, 570, 500, 832, 667,
            667, 667, 722, 667, 667, 722, 778, 389, 500, 667, 611, 889, 722, 722, 611, 722, 667,
            556, 611, 722, 667, 889, 667, 611, 611, 333, 278, 333, 570, 500, 333, 500, 500, 444,
            500, 444, 333, 500, 556, 278, 278, 500, 278, 778, 556, 500, 500, 500, 389, 389, 278,
            556, 444, 667, 500, 444, 389, 348, 220, 348, 570,
        ],
        _ => return None,
    };
    widths.get(ix).map(|w| *w as f32)
}
fn width(doc: &Document, font: &Dictionary, code: usize, ch: &str, strict: bool) -> f32 {
    // Identity CMaps map the two-byte character code directly to a CID.
    if let Some(desc) = font
        .get(b"DescendantFonts")
        .ok()
        .and_then(|v| deref_obj(doc, v)?.as_array().ok()?.first())
        .and_then(|v| deref_obj(doc, v)?.as_dict().ok())
    {
        if let Some(table) = desc
            .get(b"W")
            .ok()
            .and_then(|v| deref_obj(doc, v)?.as_array().ok())
        {
            let mut entries = table.iter();
            while let (Some(first), Some(next)) = (entries.next(), entries.next()) {
                let Ok(start) = first.as_i64() else { break };
                let offset = code as i64 - start;
                if let Some(list) = deref_obj(doc, next).and_then(|v| v.as_array().ok()) {
                    if let Some(w) = list.get(offset as usize).and_then(|w| obj_as_f32(doc, w)) {
                        return w;
                    }
                } else if let Some(w) = entries.next() {
                    if offset >= 0 && next.as_i64().unwrap_or(-1) >= code as i64 {
                        return obj_as_f32(doc, w).unwrap_or(1000.);
                    }
                }
            }
        }
        return desc
            .get(b"DW")
            .ok()
            .and_then(|v| obj_as_f32(doc, v))
            .unwrap_or(1000.);
    }
    let num = |k: &[u8]| font.get(k).ok().and_then(|v| obj_as_f32(doc, v));
    if let Some(widths) = font
        .get(b"Widths")
        .ok()
        .and_then(|o| deref_obj(doc, o))
        .and_then(|o| o.as_array().ok())
    {
        if let Some(w) = widths
            .get(code.wrapping_sub(num(b"FirstChar").unwrap_or(0.) as usize))
            .and_then(|v| obj_as_f32(doc, v))
        {
            return w;
        }
    }
    let name = font
        .get(b"BaseFont")
        .and_then(Object::as_name)
        .unwrap_or_default();
    if let Some(w) = standard_width(name, ch) {
        return w;
    }
    if strict {
        return f32::NAN;
    }
    // Estimates are for selection only. Never use them to position a replacement.
    match ch {
        " " | "." | "," | ":" | ";" | "t" | "f" => 278.,
        "i" | "l" | "I" | "'" => 222.,
        "r" => 333.,
        "m" => 833.,
        "w" => 722.,
        "M" => 833.,
        "W" => 944.,
        "s" | "v" | "x" | "y" | "z" | "c" | "k" => 500.,
        _ if ch.starts_with(|c: char| c.is_uppercase()) => 690.,
        _ => 556.,
    }
}
impl Index {
    pub fn load(path: &Path) -> Result<Self> {
        Self::read(Arc::new(Document::load(path)?), None, None)
    }
    pub fn page(path: &Path, existing: Option<&Self>, page: usize) -> Result<Self> {
        let doc = match existing {
            Some(i) => i.doc.clone(),
            None => Arc::new(Document::load(path)?),
        };
        Self::read(doc, Some(page), None)
    }
    pub fn full(&self) -> Result<Self> {
        Self::read(self.doc.clone(), None, None)
    }
    fn read(
        doc: Arc<Document>,
        only: Option<usize>,
        patch: Option<(ObjectId, Vec<u8>)>,
    ) -> Result<Self> {
        anyhow::ensure!(!doc.is_encrypted(), "Encrypted PDFs are unsupported");
        let pages = match (&patch, only) {
            (Some((id, _)), Some(page)) => vec![(page, *id)],
            _ => doc.get_pages().into_values().enumerate().collect(),
        };
        let mut runs = vec![];
        for &(page, id) in &pages {
            if only.is_some_and(|p| p != page) {
                continue;
            }
            let Some(geo) = get_page_geometry(&doc, id) else {
                continue;
            };
            let extra = extra_fonts();
            let mut fonts = doc.get_page_fonts(id)?;
            for (key, font) in &extra {
                fonts.entry(key.clone()).or_insert(font);
            }

            let mut encodings = HashMap::new();
            let mut s = State {
                ink: [0; 3],
                mode: 0,
                ctm: UNIT,
                font: vec![],
                size: 0.,
                leading: 0.,
                scale: 1.,
                rise: 0.,
                cs: 0.,
                ws: 0.,
            };
            let mut stack = vec![];
            let (mut line, mut tm) = (UNIT, UNIT);
            let content = match &patch {
                Some((_, data)) => Content::decode(data)?,
                None => Content::decode(&doc.get_page_content_with_limit(id, 64 << 20)?)?,
            };
            for (op, o) in content.operations.iter().enumerate() {
                let a = &o.operands;
                let n = |i: usize| a.get(i).and_then(|v| v.as_float().ok()).unwrap_or_default();
                let matrix = || [n(0), n(1), n(2), n(3), n(4), n(5)];
                let channel = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
                match o.operator.as_str() {
                    "rg" => s.ink = [channel(n(0)), channel(n(1)), channel(n(2))],
                    "g" => s.ink = [channel(n(0)); 3],
                    "k" => s.ink = [0, 1, 2].map(|i| channel(1. - (n(i) + n(3)).min(1.))),
                    "Tr" => s.mode = n(0) as i32,
                    "q" => stack.push(s.clone()),
                    "Q" => {
                        if let Some(prev) = stack.pop() {
                            s = prev
                        }
                    }
                    "cm" => s.ctm = mul_ctm(matrix(), s.ctm),
                    "BT" => {
                        line = UNIT;
                        tm = line
                    }
                    "Tf" => {
                        s.font = a
                            .first()
                            .and_then(|v| v.as_name().ok())
                            .unwrap_or_default()
                            .to_vec();
                        s.size = n(1)
                    }
                    "TL" => s.leading = n(0),
                    "Ts" => s.rise = n(0),
                    "Tz" => s.scale = n(0) / 100.,
                    "Tc" => s.cs = n(0),
                    "Tw" => s.ws = n(0),
                    "Tm" => {
                        line = matrix();
                        tm = line
                    }
                    "Td" | "TD" => {
                        if o.operator == "TD" {
                            s.leading = -n(1)
                        }
                        line = shift(line, n(0), n(1));
                        tm = line
                    }
                    "T*" | "'" | "\"" => {
                        line = shift(line, 0., -s.leading);
                        tm = line;
                        if o.operator == "\"" {
                            s.ws = n(0);
                            s.cs = n(1)
                        }
                    }
                    _ => {}
                }
                if !matches!(o.operator.as_str(), "Tj" | "TJ" | "'" | "\"") {
                    continue;
                }
                let Some(font) = fonts.get(&s.font) else {
                    continue;
                };
                let Some(enc) = encodings
                    .entry(s.font.clone())
                    .or_insert_with(|| font.get_font_encoding(&doc).ok())
                    .as_ref()
                else {
                    continue;
                };
                let step = if font.get(b"Subtype").and_then(Object::as_name).ok() == Some(b"Type0")
                {
                    2
                } else {
                    1
                };
                let Some(last) = a.last() else { continue };
                let parts = last
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or(std::slice::from_ref(last));
                let mut run = Run {
                    matrix: mul_ctm(tm, s.ctm),
                    advance: 0.,
                    state: s.clone(),
                    page,
                    id,
                    op,
                    font: s.font.clone(),
                    text: String::new(),
                    glyphs: vec![],
                    geo,
                };
                let mut adjustment = 0.;
                for (part, v) in parts.iter().enumerate() {
                    if let Ok(delta) = v.as_float() {
                        run.advance -= delta;
                        adjustment += delta;
                        tm = shift(tm, -delta * s.size * s.scale / 1000., 0.);
                        continue;
                    }
                    let Ok(bytes) = v.as_str() else { continue };
                    for (i, b) in bytes.chunks(step).enumerate() {
                        let ch = Document::decode_text(enc, b).unwrap_or_default();
                        let code = b.iter().fold(0usize, |x, c| x * 256 + *c as usize);
                        let w = width(&doc, font, code, &ch, false) * s.size * s.scale / 1000.;
                        if s.size * s.scale != 0. {
                            run.advance +=
                                (w + s.scale * (s.cs + if b == b" " { s.ws } else { 0. })) * 1000.
                                    / (s.size * s.scale);
                        }
                        let start = run.text.len();
                        run.text.push_str(&ch);
                        run.glyphs.push(Glyph {
                            text: start..run.text.len(),
                            part,
                            adjustment,
                            bytes: i * step..i * step + b.len(),
                            rect: bounds(
                                mul_ctm(tm, s.ctm),
                                0.,
                                s.rise - s.size * 0.22,
                                w,
                                s.size * 1.05,
                            ),
                        });
                        tm = shift(
                            tm,
                            w + s.scale * (s.cs + if b == b" " { s.ws } else { 0. }),
                            0.,
                        );
                    }
                }
                if !run.text.is_empty() {
                    runs.push(run)
                }
            }
        }
        Ok(Self {
            doc,
            runs,
            pages: pages.len(),
            patch,
        })
    }
    pub fn find(&self, q: &str) -> Vec<Hit> {
        let mut hits = vec![];
        if q.is_empty() {
            return hits;
        }
        let q = q.to_ascii_lowercase();
        for (run, r) in self.runs.iter().enumerate() {
            for (start, _) in r.text.to_ascii_lowercase().match_indices(&q) {
                let end = start + q.len();
                let range = r.glyphs.partition_point(|g| g.text.end <= start)
                    ..r.glyphs.partition_point(|g| g.text.start < end);
                let gs = &r.glyphs[range.clone()];
                if gs.first().map(|g| g.text.start) != Some(start)
                    || gs.last().map(|g| g.text.end) != Some(end)
                {
                    continue;
                }
                hits.push(self.hit(run, range));
            }
        }
        hits
    }

    fn hit(&self, run: usize, range: Range<usize>) -> Hit {
        let r = &self.runs[run];
        let gs = &r.glyphs[range.clone()];
        let raw = gs.iter().fold(gs[0].rect, |a, g| {
            let b = g.rect;
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        });
        let [x, y, u, v] = bounds(
            pdf_to_visual_ctm(r.geo),
            raw[0],
            raw[1],
            raw[2] - raw[0],
            raw[3] - raw[1],
        );
        let (w, h) = r.geo.visual_size();
        Hit {
            page: r.page,
            visual: [x / w, 1. - v / h, u / w, 1. - y / h],
            raw,
            run,
            range,
        }
    }
    pub fn text(&self, h: &Hit) -> &str {
        let r = &self.runs[h.run];
        let gs = &r.glyphs[h.range.clone()];
        &r.text[gs[0].text.start..gs.last().unwrap().text.end]
    }
    pub fn pick(&self, page: usize, x: f32, y: f32, nearest: bool) -> Option<Hit> {
        let first = self.runs.partition_point(|r| r.page < page);
        let mut best = None;
        let mut distance = if nearest { f32::MAX } else { 2.25 };
        for (i, r) in self
            .runs
            .iter()
            .enumerate()
            .skip(first)
            .take_while(|(_, r)| r.page == page)
        {
            let (w, h) = r.geo.visual_size();
            let [_, _, _, _, px, py] = shift(visual_to_pdf_ctm(r.geo), x * w, (1. - y) * h);
            for (j, g) in r.glyphs.iter().enumerate() {
                if g.text.is_empty() {
                    continue;
                }
                let [l, b, u, t] = g.rect;
                let d = (l - px).max(px - u).max(0.).powi(2) + (b - py).max(py - t).max(0.).powi(2);
                if d < distance {
                    best = Some((i, j));
                    distance = d;
                    if d == 0. {
                        break;
                    }
                }
            }
            if distance == 0. {
                break;
            }
        }
        best.map(|(i, j)| self.hit(i, j..j + 1))
    }
    pub fn word(&self, h: &Hit) -> Hit {
        let r = &self.runs[h.run];
        let mut span = h.range.clone();
        let same = |g: &Glyph| !r.text[g.text.clone()].trim().is_empty();
        if same(&r.glyphs[span.start]) {
            while span.start > 0
                && same(&r.glyphs[span.start - 1])
                && r.glyphs[span.start].adjustment - r.glyphs[span.start - 1].adjustment > -150.
            {
                span.start -= 1
            }
            while span.end < r.glyphs.len()
                && same(&r.glyphs[span.end])
                && r.glyphs[span.end].adjustment - r.glyphs[span.end - 1].adjustment > -150.
            {
                span.end += 1
            }
        }
        self.hit(h.run, span)
    }
    pub fn selection(&self, a: &Hit, b: &Hit) -> Vec<Hit> {
        let (a, b) = if (a.run, a.range.start) > (b.run, b.range.start) {
            (b, a)
        } else {
            (a, b)
        };
        (a.run..=b.run)
            .map(|i| {
                let start = if i == a.run { a.range.start } else { 0 };
                let end = if i == b.run {
                    b.range.end
                } else {
                    self.runs[i].glyphs.len()
                };
                self.hit(i, start..end)
            })
            .collect()
    }
    pub fn copy(&self, hits: &[Hit]) -> String {
        let mut out = String::new();
        for (i, h) in hits.iter().enumerate() {
            if i > 0 {
                let prev = &hits[i - 1];
                if prev.page != h.page || prev.raw[3] <= h.raw[1] || prev.raw[1] >= h.raw[3] {
                    out.push('\n')
                } else if h.raw[0] - prev.raw[2] > (h.raw[3] - h.raw[1]) * 0.15
                    && !out.ends_with(' ')
                    && !self.text(h).starts_with(' ')
                {
                    out.push(' ')
                }
            }
            out.push_str(self.text(h));
        }
        out
    }
    pub fn font(&self, h: &Hit) -> String {
        let r = &self.runs[h.run];
        if let Some(name) = self.extra_name(r) {
            return name.to_owned();
        }
        self.doc
            .get_page_fonts(r.id)
            .ok()
            .and_then(|f| {
                Some(
                    String::from_utf8_lossy(f.get(&r.font)?.get(b"BaseFont").ok()?.as_name().ok()?)
                        .into_owned(),
                )
            })
            .unwrap_or_else(|| "Original font".into())
    }
    pub fn validate(&self, h: &Hit, text: &str) -> Result<(Vec<u8>, f32)> {
        let r = &self.runs[h.run];
        let gs = &r.glyphs[h.range.clone()];
        anyhow::ensure!(
            !gs.iter().any(|g| g.text.is_empty()),
            "Cannot edit undecoded glyphs"
        );
        let fonts = self.doc.get_page_fonts(r.id)?;
        let extra = extra_fonts();
        let font = fonts
            .get(&r.font)
            .copied()
            .or_else(|| extra.get(&r.font))
            .context("Font unavailable")?;
        let enc = font.get_font_encoding(&self.doc)?;
        let bytes = Document::encode_text(&enc, text);
        anyhow::ensure!(
            Document::decode_text(&enc, &bytes)? == text,
            "Original font cannot encode this text"
        );
        let name = self.font(h);
        if name.contains('+') || font.has(b"ToUnicode") {
            anyhow::ensure!(
                text.chars()
                    .all(|c| self.runs.iter().any(|other| other.id == r.id
                        && other.font == r.font
                        && other.text.contains(c))),
                "Font subset lacks verified glyphs for this replacement"
            );
        }
        // Widths and TJ displacements are both expressed in thousandths of an em.
        let state = &r.state;
        anyhow::ensure!(
            state.size > 0. && state.cs >= 0. && state.ws >= 0. && state.scale > 0.,
            "Unsupported text spacing"
        );
        let step = gs[0].bytes.len();
        let advance = |data: &[u8]| -> Result<f32> {
            let mut total = 0.;
            for b in data.chunks(step) {
                let ch = Document::decode_text(&enc, b)?;
                let code = b.iter().fold(0usize, |v, c| v * 256 + *c as usize);
                let w = width(&self.doc, font, code, &ch, true);
                anyhow::ensure!(w.is_finite() && w > 0., "Unknown glyph width");
                total +=
                    w + 1000. * (state.cs + if b == b" " { state.ws } else { 0. }) / state.size;
            }
            Ok(total)
        };
        let original = Document::encode_text(&enc, self.text(h));
        anyhow::ensure!(
            original.len() == gs.len() * step && bytes.len().is_multiple_of(step),
            "Unsupported font encoding"
        );
        let delta = advance(&bytes)? - advance(&original)? + gs.last().unwrap().adjustment
            - gs[0].adjustment;
        anyhow::ensure!(
            delta <= 0.001,
            "Text is too wide. Shorten it or select more text to keep the original size."
        );
        Ok((bytes, delta))
    }
    // Only the affected content stream changes. Page resources and fonts stay shared.
    pub fn edited(&self, changes: &[Change]) -> Result<Self> {
        let page = changes.first().context("No edits")?.hit.page;
        anyhow::ensure!(
            changes.iter().all(|c| c.hit.page == page),
            "Expected one page"
        );
        let mut edits = HashMap::new();
        let mut sorted = changes.to_vec();
        sorted.sort_by_key(|c| std::cmp::Reverse((c.hit.run, c.hit.range.start)));
        for c in sorted {
            let h = c.hit;
            let r = &self.runs[h.run];
            if let Some(text) = c.replacement {
                let (bytes, delta) = self.validate(&h, &text)?;
                if let std::collections::hash_map::Entry::Vacant(e) = edits.entry(r.id) {
                    let content = match &self.patch {
                        Some((_, bytes)) => Content::decode(bytes)?,
                        None => {
                            Content::decode(&self.doc.get_page_content_with_limit(r.id, 64 << 20)?)?
                        }
                    };
                    anyhow::ensure!(
                        !content.operations.iter().any(|o| o.operator == "BI"),
                        "Inline images prevent safe text editing on this page"
                    );
                    e.insert(content);
                }
                let gs = &r.glyphs[h.range];
                let op = &mut edits.get_mut(&r.id).unwrap().operations[r.op];
                let range = gs[0].bytes.start..gs.last().unwrap().bytes.end;
                // Work right to left so earlier byte and array offsets remain valid.
                if delta.abs() >= 0.001 && op.operator == "Tj" {
                    op.operator = "TJ".into();
                    op.operands = vec![Object::Array(std::mem::take(&mut op.operands))];
                }
                let part = gs[0].part;
                let last = op.operands.last_mut().unwrap();
                let end_part = gs.last().unwrap().part;
                if part != end_part {
                    let Object::Array(arr) = last else {
                        bail!("Invalid text array")
                    };
                    let mut prefix = arr[part].as_str()?[..range.start].to_vec();
                    prefix.extend(bytes);
                    let suffix = arr[end_part].as_str()?[range.end..].to_vec();
                    arr.splice(
                        part..=end_part,
                        [
                            Object::String(prefix, StringFormat::Hexadecimal),
                            Object::Real(delta.into()),
                            Object::String(suffix, StringFormat::Hexadecimal),
                        ],
                    );
                    continue;
                }
                let obj = match last {
                    Object::Array(arr) => &mut arr[part],
                    v => v,
                };
                let Object::String(data, format) = obj else {
                    bail!("Invalid text operand")
                };
                *format = StringFormat::Hexadecimal;
                if delta.abs() < 0.001 {
                    data.splice(range, bytes);
                } else {
                    let suffix = data.split_off(range.end);
                    data.splice(range, bytes);
                    let Object::Array(arr) = op.operands.last_mut().unwrap() else {
                        bail!("Cannot preserve spacing for this text operator")
                    };
                    arr.splice(
                        part + 1..part + 1,
                        [
                            Object::Real(delta.into()),
                            Object::String(suffix, StringFormat::Hexadecimal),
                        ],
                    );
                }
            }
        }
        let (id, content) = edits.into_iter().next().context("No text changes")?;
        let data = content.encode()?;
        anyhow::ensure!(
            Content::decode(&data)?.operations.len() == content.operations.len(),
            "Could not preserve page content"
        );

        Self::read(self.doc.clone(), Some(page), Some((id, data)))
    }

    // Construct a one-page stream in RAM for the native preview renderer.
    // Follow resource references only, never the parent page tree.
    pub fn preview(&self) -> Result<Vec<u8>> {
        let (id, data) = self.patch.as_ref().context("Missing edited page")?;
        let mut out = Document::with_version(self.doc.version.clone());
        out.max_id = self.doc.max_id;
        let pages = out.new_object_id();
        let mut page = dictionary! {"Type"=>"Page","Parent"=>pages};
        for k in [
            "MediaBox",
            "CropBox",
            "Rotate",
            "Resources",
            "Group",
            "UserUnit",
            "Annots",
        ] {
            if let Some(v) = find_inherited_attr(&self.doc, *id, k.as_bytes()) {
                page.set(k, v.clone());
            }
        }
        self.install_fonts(&mut page, *id)?;
        let stream = out.add_object(Stream::new(dictionary! {}, data.clone()));
        page.set("Contents", stream);
        out.objects.insert(*id, Object::Dictionary(page));
        out.objects.insert(
            pages,
            Object::Dictionary(
                dictionary! {"Type"=>"Pages","Kids"=>vec![Object::Reference(*id)],"Count"=>1},
            ),
        );
        let root = out.add_object(dictionary! {"Type"=>"Catalog","Pages"=>pages});
        out.trailer.set("Root", root);
        fn refs(o: &Object, q: &mut Vec<ObjectId>) {
            match o {
                Object::Reference(id) => q.push(*id),
                Object::Array(a) => {
                    for v in a {
                        refs(v, q)
                    }
                }
                Object::Dictionary(d) => {
                    for (_, v) in d.iter() {
                        refs(v, q)
                    }
                }
                Object::Stream(st) => {
                    for (_, v) in st.dict.iter() {
                        refs(v, q)
                    }
                }
                _ => (),
            }
        }
        let mut queue = vec![];
        refs(&out.objects[id], &mut queue);
        while let Some(key) = queue.pop() {
            if out.objects.contains_key(&key) {
                continue;
            }
            if let Some(obj) = self.doc.objects.get(&key) {
                if obj.as_dict().is_ok_and(|d| {
                    matches!(
                        d.get(b"Type").and_then(Object::as_name),
                        Ok(b"Page" | b"Pages" | b"Catalog")
                    )
                }) {
                    continue;
                }
                refs(obj, &mut queue);
                out.objects.insert(key, obj.clone());
            }
        }
        out.renumber_objects();
        let mut bytes = vec![];
        out.save_to(&mut bytes)?;
        Ok(bytes)
    }

    pub fn export(&self, path: &Path, patches: &[Arc<Index>], marks: &[Hit]) -> Result<()> {
        anyhow::ensure!(!path.exists(), "Choose a new file name");
        let mut doc = (*self.doc).clone();
        let ids = doc.get_pages();
        for patch in patches {
            let (id, data) = patch.patch.as_ref().context("Missing content")?;
            let stream = doc.add_object(Stream::new(dictionary! {}, data.clone()));
            patch.install_fonts(doc.get_dictionary_mut(*id)?, *id)?;
            doc.get_dictionary_mut(*id)?.set("Contents", stream);
        }
        for h in marks {
            let id = *ids.get(&(h.page as u32 + 1)).context("Missing page")?;

            let [x, y, u, v] = h.raw;
            let annot=doc.add_object(dictionary!{"Type"=>"Annot","Subtype"=>"Highlight","Rect"=>vec![x.into(),y.into(),u.into(),v.into()],"QuadPoints"=>vec![x.into(),v.into(),u.into(),v.into(),x.into(),y.into(),u.into(),y.into()],"C"=>vec![1.into(),1.into(),0.into()],"F"=>4,"CA"=>0.45f32});
            let mut arr = match doc.get_dictionary(id)?.get(b"Annots") {
                Ok(o) => doc.dereference(o)?.1.as_array()?.clone(),
                Err(_) => vec![],
            };
            arr.push(annot.into());
            doc.get_dictionary_mut(id)?.set("Annots", arr);
        }
        anyhow::ensure!(doc.get_pages().len() == self.pages, "Page count changed");
        let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
        doc.save_to(tmp.as_file_mut())?;
        tmp.as_file().sync_all()?;
        tmp.persist_noclobber(path).map_err(|e| e.error)?;
        Ok(())
    }
    #[cfg(test)]
    fn save(&self, path: &Path, changes: &[Change]) -> Result<()> {
        let patch = Arc::new(self.edited(changes)?);
        let bytes = patch.preview()?;
        anyhow::ensure!(
            Document::load_mem(&bytes)?.get_pages().len() == 1,
            "Preview page count"
        );
        self.export(
            path,
            &[patch],
            &changes
                .iter()
                .filter(|c| c.replacement.is_none())
                .map(|c| c.hit.clone())
                .collect::<Vec<_>>(),
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn editor_roundtrip() {
        let dir = std::env::temp_dir().join(format!(
            "rustpdf-editor-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let input = dir.join("source.pdf");
        let output = dir.join("edited.pdf");
        let mut doc = Document::with_version("1.6");
        let pages = doc.new_object_id();
        let font=doc.add_object(dictionary!{"Type"=>"Font","Subtype"=>"Type1","BaseFont"=>"Courier","Encoding"=>"WinAnsiEncoding"});
        let source=b"q 1 0 0 rg 20 20 10 10 re f Q BT /F1 10 Tf 20 100 Td (Cat cat dog) Tj 0 -20 Td [(Split) -5 (word)] TJ ET";
        let content = doc.add_object(Stream::new(dictionary! {}, source.to_vec()));
        let page=doc.add_object(dictionary!{
            "Type"=>"Page","Parent"=>pages,"MediaBox"=>vec![0.into(),0.into(),200.into(),200.into()],
            "Rotate"=>90,"Resources"=>dictionary!{"Font"=>dictionary!{"F1"=>font}},
            "Contents"=>content,"Annots"=>vec![Object::Dictionary(dictionary!{"Subtype"=>"Text"})]
        });
        doc.objects.insert(
            pages,
            Object::Dictionary(
                dictionary! {"Type"=>"Pages","Kids"=>vec![Object::Reference(page)],"Count"=>1},
            ),
        );
        let root = doc.add_object(dictionary! {"Type"=>"Catalog","Pages"=>pages});
        doc.trailer.set("Root", root);
        doc.save(&input).unwrap();
        let original = fs::read(&input).unwrap();
        let idx = Index::load(&input).unwrap();
        let hits = idx.find("cat");
        assert_eq!(hits.len(), 2);
        assert!((hits[0].visual[1] - 0.1).abs() < 0.001);
        assert_eq!(idx.font(&hits[0]), "Courier");
        assert!(idx.validate(&hits[0], "🌻").is_err());
        assert!(idx.validate(&idx.find("Splitword")[0], "word").is_ok());
        assert!(standard_width(b"Helvetica", "W") > standard_width(b"Helvetica", "i"));
        let split = dir.join("split.pdf");
        idx.save(
            &split,
            &[Change {
                hit: idx.find("litwo")[0].clone(),
                replacement: Some("ace".into()),
            }],
        )
        .unwrap();
        let joined = Index::load(&split).unwrap();
        assert_eq!(joined.find("Spacerd").len(), 1);
        assert!((joined.find("rd")[0].raw[0] - idx.find("rd")[0].raw[0]).abs() < 0.001);
        fs::remove_file(split).unwrap();
        assert!(idx.validate(&hits[0], "Bird").is_err());
        let picked = idx.pick(0, 0.5, 0.11, false).unwrap();
        assert_eq!(idx.text(&idx.word(&picked)), "Cat");
        assert_eq!(idx.copy(&idx.selection(&hits[1], &picked)), "Cat cat");
        let changes = [
            Change {
                hit: hits[0].clone(),
                replacement: Some("Bat".into()),
            },
            Change {
                hit: hits[1].clone(),
                replacement: Some("Ox".into()),
            },
            Change {
                hit: idx.find("word")[0].clone(),
                replacement: None,
            },
        ];
        assert!(idx.save(&input, &changes).is_err());
        idx.save(&output, &changes).unwrap();
        let after = Index::load(&output).unwrap();
        assert_eq!(fs::read(&input).unwrap(), original);
        assert_eq!(after.font(&after.find("Bat Ox dog")[0]), "Courier");
        assert!(after.find("cat").is_empty());
        assert_eq!(after.find("dog")[0].raw, idx.find("dog")[0].raw);
        let annots = after
            .doc
            .get_dictionary(page)
            .unwrap()
            .get(b"Annots")
            .unwrap()
            .as_array()
            .unwrap();
        assert_eq!(annots.len(), 2);
        assert_eq!(
            after
                .doc
                .dereference(&annots[1])
                .unwrap()
                .1
                .as_dict()
                .unwrap()
                .get(b"Subtype")
                .unwrap()
                .as_name()
                .unwrap(),
            b"Highlight"
        );
        let ops = Content::decode(&after.doc.get_page_content(page)).unwrap();
        assert_eq!(ops.operations[2].operator, "re");
        #[cfg(windows)]
        {
            let render = |path: &Path| {
                crate::pdf_preview::PdfSession::open(path)
                    .unwrap()
                    .render_page(0, 400)
                    .unwrap()
            };
            let before = render(&input);
            let edited = render(&output);
            assert_eq!((before.width, before.height), (edited.width, edited.height));
            assert_ne!(before.rgba, edited.rgba);
            // The rotated red square lies well to the left of the changed text.
            for (a, b) in before
                .rgba
                .chunks_exact(before.width * 4)
                .zip(edited.rgba.chunks_exact(edited.width * 4))
            {
                assert_eq!(&a[..before.width], &b[..before.width]);
            }
        }
        fs::remove_file(input).unwrap();
        fs::remove_file(output).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
