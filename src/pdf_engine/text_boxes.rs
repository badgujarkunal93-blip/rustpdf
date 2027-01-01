use super::*;

pub const TYPEFACES: [&str; 12] = [
    "Helvetica",
    "Helvetica-Bold",
    "Helvetica-Oblique",
    "Helvetica-BoldOblique",
    "Times-Roman",
    "Times-Bold",
    "Times-Italic",
    "Times-BoldItalic",
    "Courier",
    "Courier-Bold",
    "Courier-Oblique",
    "Courier-BoldOblique",
];

fn key(name: &str) -> Vec<u8> {
    format!("RustPDFBox_{name}").into_bytes()
}
pub(super) fn extra_fonts() -> HashMap<Vec<u8>, Dictionary> {
    TYPEFACES.iter().map(|name|(key(name),dictionary!{"Type"=>"Font","Subtype"=>"Type1","BaseFont"=>*name,"Encoding"=>"WinAnsiEncoding"})).collect()
}

#[derive(Clone)]
pub struct TextBox {
    pub hit: Hit,
    hits: Vec<Hit>,
    geo: PageGeometry,
    pub text: String,
    pub face: Option<&'static str>,
    pub ink: [u8; 3],
    pub size: f32,
    pub x: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
    pub reflow: bool,
}
impl TextBox {
    pub fn changed(&self, old: &Self) -> bool {
        self.text != old.text
            || self.face != old.face
            || self.ink != old.ink
            || self.x != old.x
            || self.top != old.top
            || self.width != old.width
            || self.size != old.size
    }
    pub fn visual(&self) -> [f32; 4] {
        let [x, y, u, v] = bounds(
            pdf_to_visual_ctm(self.geo),
            self.x,
            self.top - self.height,
            self.width,
            self.height,
        );
        let (w, h) = self.geo.visual_size();
        [x / w, 1. - v / h, u / w, 1. - y / h]
    }
    pub fn translate(&mut self, dx: f32, dy: f32) {
        let (w, h) = self.geo.visual_size();
        let [a, b, c, d, _, _] = visual_to_pdf_ctm(self.geo);
        self.x = (self.x + a * dx * w - c * dy * h)
            .clamp(self.geo.x0, (self.geo.x1 - self.width).max(self.geo.x0));
        self.top = (self.top + b * dx * w - d * dy * h)
            .clamp((self.geo.y0 + self.height).min(self.geo.y1), self.geo.y1);
    }
    pub fn resize(&mut self, scale: f32) {
        let factor = (self.size * scale).clamp(1., 512.) / self.size;
        self.size *= factor;
        self.width *= factor;
        self.height *= factor;
    }
}

fn op(name: &str, values: &[f32]) -> Operation {
    Operation::new(name, values.iter().map(|v| Object::from(*v)).collect())
}
fn string(v: Vec<u8>) -> Object {
    Object::String(v, StringFormat::Hexadecimal)
}

impl Index {
    pub(super) fn extra_name(&self, r: &Run) -> Option<&'static str> {
        if !r.font.starts_with(b"RustPDFBox_")
            || self.doc.get_page_fonts(r.id).ok()?.contains_key(&r.font)
        {
            return None;
        }
        TYPEFACES.into_iter().find(|n| key(n) == r.font)
    }
    pub(super) fn install_fonts(&self, page: &mut Dictionary, id: ObjectId) -> Result<()> {
        let extra = extra_fonts();
        let present = self.doc.get_page_fonts(id)?;
        let used: HashSet<_> = self
            .runs
            .iter()
            .filter(|r| r.id == id && extra.contains_key(&r.font) && !present.contains_key(&r.font))
            .map(|r| r.font.clone())
            .collect();
        if used.is_empty() {
            return Ok(());
        }
        // Copy the resource dictionaries so other pages that share them are untouched.
        let mut res = resolve_resources_chain(&self.doc, id);
        let mut fonts = res
            .get(b"Font")
            .ok()
            .and_then(|o| deref_obj(&self.doc, o)?.as_dict().ok())
            .cloned()
            .unwrap_or_default();
        for k in used {
            fonts.set(k.clone(), Object::Dictionary(extra[&k].clone()));
        }
        res.set("Font", fonts);
        page.set("Resources", res);
        Ok(())
    }
    fn full_run(&self, i: usize) -> Hit {
        self.hit(i, 0..self.runs[i].glyphs.len())
    }
    fn joins(&self, a: usize, b: usize) -> bool {
        let (left, right) = (&self.runs[a], &self.runs[b]);
        if left.page != right.page
            || left.font != right.font
            || left.state.ink != right.state.ink
            || right.op - left.op > 12
        {
            return false;
        }
        let [x, y, u, v] = self.full_run(a).raw;
        let [l, t, _, top] = self.full_run(b).raw;
        let h = v - y;
        if h <= 0. || ((top - t) - h).abs() > h * 0.09 {
            return false;
        }
        // Adjacent fragments on one baseline, or aligned lines in one column.
        ((v - top).abs() < h * 0.2 && l >= u - h * 0.15 && l - u < h * 0.85)
            || ((x - l).abs() < h * 0.7 && (0.85 * h..=1.55 * h).contains(&(v - top)))
    }
    pub fn text_box(&self, hit: &Hit) -> TextBox {
        let r = &self.runs[hit.run];
        let mut first = hit.run;
        let mut last = first;
        while first > 0 && self.joins(first - 1, first) {
            first -= 1
        }
        while last + 1 < self.runs.len() && self.joins(last, last + 1) {
            last += 1
        }
        let hits: Vec<_> = (first..=last).map(|i| self.full_run(i)).collect();
        let mut rect = hits[0].raw;
        for h in &hits {
            for i in 0..2 {
                rect[i] = rect[i].min(h.raw[i]);
                rect[i + 2] = rect[i + 2].max(h.raw[i + 2]);
            }
        }
        let size = (r.matrix[2].hypot(r.matrix[3]) * r.state.size)
            .abs()
            .max(0.01);
        TextBox {
            hit: hits[0].clone(),
            text: self.copy(&hits),
            hits,
            geo: r.geo,
            face: None,
            ink: r.state.ink,
            size,
            x: rect[0],
            top: rect[3],
            width: (rect[2] - rect[0]).max(0.1),
            height: (rect[3] - rect[1]).max(0.1),
            reflow: false,
        }
    }

    pub fn updated_extent(&self, old: &TextBox, original: &Self) -> Option<(f32, f32)> {
        let before = original
            .runs
            .iter()
            .filter(|r| r.page == old.hit.page)
            .count()
            - old.hits.len();
        let mut bounds = self.full_run_checked(before)?.raw;
        for i in before + 1..self.runs.len() {
            let r = self.full_run(i).raw;
            bounds[0] = bounds[0].min(r[0]);
            bounds[1] = bounds[1].min(r[1]);
            bounds[2] = bounds[2].max(r[2]);
            bounds[3] = bounds[3].max(r[3]);
        }
        Some((bounds[2] - bounds[0], bounds[3] - bounds[1]))
    }
    fn full_run_checked(&self, i: usize) -> Option<Hit> {
        self.runs.get(i).map(|_| self.full_run(i))
    }
    pub fn apply_box(&self, old: &TextBox, draft: &TextBox) -> Result<Self> {
        let r = &self.runs[old.hit.run];
        let page = r.page;
        let id = r.id;
        let mut content = match &self.patch {
            Some((_, bytes)) => Content::decode(bytes)?,
            None => Content::decode(&self.doc.get_page_content_with_limit(id, 64 << 20)?)?,
        };
        anyhow::ensure!(
            !content.operations.iter().any(|o| o.operator == "BI"),
            "Inline images prevent safe text editing on this page"
        );
        let mut ops = vec![
            op("q", &[]),
            op("BT", &[]),
            op("rg", &draft.ink.map(|v| v as f32 / 255.)),
        ];
        let preserve = draft.face.is_none() && draft.text == old.text && !draft.reflow;
        let scale = draft.size / old.size;
        for h in &old.hits {
            let run = &self.runs[h.run];
            let s = &run.state;
            anyhow::ensure!(
                s.mode == 0 && s.size > 0. && s.scale > 0.,
                "This text uses an unsupported drawing mode"
            );
            let show = &mut content.operations[run.op];
            anyhow::ensure!(
                matches!(show.operator.as_str(), "TJ" | "Tj"),
                "This text uses an unsupported line operator"
            );
            if preserve {
                // Keep the original encoded glyphs, kerning and orientation.
                let [a, b, c, d, x, y] = run.matrix;
                let m = [
                    a * scale,
                    b * scale,
                    c * scale,
                    d * scale,
                    draft.x + (x - old.x) * scale,
                    draft.top + (y - old.top) * scale,
                ];
                ops.extend([
                    Operation::new("Tf", vec![Object::Name(run.font.clone()), s.size.into()]),
                    op("Tz", &[s.scale * 100.]),
                    op("Tc", &[s.cs]),
                    op("Tw", &[s.ws]),
                    op("Ts", &[s.rise]),
                    op("Tm", &m),
                    show.clone(),
                ]);
            }
            // Advance the original text cursor without drawing any old glyphs.
            *show = Operation::new(
                "TJ",
                vec![Object::Array(vec![Object::Real((-run.advance).into())])],
            );
        }
        if !preserve && !draft.text.is_empty() {
            anyhow::ensure!(
                r.matrix[0] > 0.
                    && r.matrix[3] > 0.
                    && r.matrix[1].abs() < 0.001
                    && r.matrix[2].abs() < 0.001,
                "This angled text can be moved, scaled or recolored only"
            );
            let fonts = self.doc.get_page_fonts(id)?;
            let extras = extra_fonts();
            let name = draft.face.map(key).unwrap_or_else(|| r.font.clone());
            anyhow::ensure!(
                draft.face.is_none()
                    || !fonts.contains_key(&name)
                    || fonts[&name].get(b"BaseFont")?.as_name()? == draft.face.unwrap().as_bytes(),
                "Conflicting page font name"
            );
            let font = fonts
                .get(&name)
                .copied()
                .or_else(|| extras.get(&name))
                .context("Font unavailable")?;
            let encoding = font.get_font_encoding(&self.doc)?;
            let step = if font.get(b"Subtype")?.as_name()? == b"Type0" {
                2
            } else {
                1
            };
            if draft.face.is_none() && (self.font(&old.hit).contains('+') || font.has(b"ToUnicode"))
            {
                let known: HashSet<_> = self
                    .runs
                    .iter()
                    .filter(|other| other.id == id && other.font == name)
                    .flat_map(|other| other.text.chars())
                    .collect();
                anyhow::ensure!(
                    draft
                        .text
                        .chars()
                        .all(|ch| ch == '\n' || known.contains(&ch)),
                    "The embedded font is missing characters. Choose a different font."
                );
            }
            let encode = |text: &str| -> Result<(Vec<u8>, f32)> {
                let bytes = Document::encode_text(&encoding, text);
                anyhow::ensure!(
                    bytes.len().is_multiple_of(step)
                        && Document::decode_text(&encoding, &bytes)? == text,
                    "The chosen font cannot display this text"
                );
                let mut length = 0.;
                for b in bytes.chunks(step) {
                    let ch = Document::decode_text(&encoding, b)?;
                    let code = b.iter().fold(0usize, |x, c| x * 256 + *c as usize);
                    let w = width(&self.doc, font, code, &ch, true);
                    anyhow::ensure!(
                        w > 0. && w.is_finite(),
                        "Missing font metrics. Try another font."
                    );
                    length += w * draft.size / 1000.;
                }
                Ok((bytes, length))
            };
            ops.extend([
                Operation::new("Tf", vec![Object::Name(name), draft.size.into()]),
                op("Tz", &[100.]),
                op("Tc", &[0.]),
                op("Tw", &[0.]),
                op("Ts", &[0.]),
            ]);
            let mut y = draft.top - 0.83 * draft.size;
            for line in draft.text.split('\n') {
                let mut data = vec![];
                let mut length = 0.;
                for word in line.split_inclusive(' ') {
                    let (bytes, w) = encode(word)?;
                    if length > 0. && length + w > draft.width + 0.1 {
                        ops.extend([
                            op("Tm", &[1., 0., 0., 1., draft.x, y]),
                            Operation::new("Tj", vec![string(std::mem::take(&mut data))]),
                        ]);
                        length = 0.;
                        y -= 1.22 * draft.size;
                    }
                    length += w;
                    data.extend(bytes);
                }
                ops.extend([
                    op("Tm", &[1., 0., 0., 1., draft.x, y]),
                    Operation::new("Tj", vec![string(data)]),
                ]);
                y -= 1.22 * draft.size;
            }
        }
        ops.extend([op("ET", &[]), op("Q", &[])]);
        let mut all = vec![op("q", &[])];
        all.extend(content.operations);
        all.push(op("Q", &[]));
        all.extend(ops);
        let bytes = Content { operations: all }.encode()?;
        let next = Self::read(self.doc.clone(), Some(page), Some((id, bytes)))?;
        let untouched = self.runs.iter().filter(|a| a.page == page).count() - old.hits.len();
        anyhow::ensure!(
            next.runs.len() >= untouched && (draft.text.is_empty() || next.runs.len() > untouched),
            "Could not preserve the text layer"
        );
        let geo = r.geo;
        let intersect = |a: [f32; 4], b: [f32; 4]| {
            a[2].min(b[2]) - a[0].max(b[0]) > 0.6 && a[3].min(b[3]) - a[1].max(b[1]) > 0.6
        };
        for i in untouched..next.runs.len() {
            let rect = next.full_run(i).raw;
            anyhow::ensure!(
                rect[0] >= geo.x0 - 0.5
                    && rect[2] <= geo.x1 + 0.5
                    && rect[1] >= geo.y0 - 0.5
                    && rect[3] <= geo.y1 + 0.5,
                "Keep the box inside the page"
            );
            for j in 0..untouched {
                let other = next.full_run(j).raw;
                anyhow::ensure!(
                    !intersect(rect, other) || old.hits.iter().any(|h| intersect(h.raw, other)),
                    "Text overlaps another box. Move it or reduce its size."
                );
            }
        }
        Ok(next)
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_move_scale_reflow_and_export_without_touching_shared_resources() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("original.pdf");
        let mut pdf = Document::with_version("1.5");
        let pages = pdf.new_object_id();
        let font=pdf.add_object(dictionary!{"Type"=>"Font","Subtype"=>"Type1","BaseFont"=>"Courier","Encoding"=>"WinAnsiEncoding"});
        let res = pdf.add_object(dictionary! {"Font"=>dictionary!{"F"=>font}});
        let data=b"q 0 0 1 rg 10 10 20 20 re f Q BT /F 14 Tf 30 300 Td (Alpha beta) Tj 0 -18 Td (Third line) Tj 220 18 Td (Column) Tj ET";
        let stream = pdf.add_object(Stream::new(dictionary! {}, data.to_vec()));
        let ids=[0,1].map(|_|pdf.add_object(dictionary!{"Type"=>"Page","Parent"=>pages,"MediaBox"=>vec![0.into(),0.into(),400.into(),400.into()],"Contents"=>stream,"Resources"=>res}));
        pdf.objects.insert(
            pages,
            Object::Dictionary(
                dictionary! {"Type"=>"Pages","Kids"=>vec![ids[0].into(),ids[1].into()],"Count"=>2},
            ),
        );
        let root = pdf.add_object(dictionary! {"Type"=>"Catalog","Pages"=>pages});
        pdf.trailer.set("Root", root);
        pdf.save(&path).unwrap();
        let index = Index::load(&path).unwrap();
        let old = index.text_box(&index.find("beta")[0]);
        assert_eq!(old.text, "Alpha beta\nThird line");
        let mut draft = old.clone();
        draft.resize(1.5);
        draft.translate(0.05, 0.15);
        draft.ink = [18, 80, 190];
        let patch = index.apply_box(&old, &draft).unwrap();
        let moved = patch.text_box(&patch.find("Alpha")[0]);
        assert_eq!(moved.text, old.text);
        assert!((moved.x - 50.).abs() < 0.01);
        assert!((moved.size - 21.).abs() < 0.01);
        assert_eq!(moved.ink, draft.ink);
        assert_eq!(patch.find("Column")[0].raw, index.find("Column")[0].raw);
        let mut collision = old.clone();
        collision.translate(0.55, 0.);
        assert!(index.apply_box(&old, &collision).is_err());
        let mut styled = moved.clone();
        styled.text = "New headline".into();
        styled.face = Some("Helvetica-Bold");
        styled.width = 175.;
        styled.ink = [180, 30, 60];
        let changed = Arc::new(patch.apply_box(&moved, &styled).unwrap());
        assert_eq!(changed.font(&changed.find("headline")[0]), "Helvetica-Bold");
        let mut wrap = styled.clone();
        wrap.width = 86.;
        wrap.text = "One two three".into();
        wrap.reflow = true;
        let wrapped = patch.apply_box(&moved, &wrap).unwrap();
        assert!(wrapped.find("three")[0].raw[1] < wrapped.find("One")[0].raw[1]);
        let out = dir.path().join("styled.pdf");
        index
            .export(&out, std::slice::from_ref(&changed), &[])
            .unwrap();
        let reopened = Index::load(&out).unwrap();
        let h = &reopened.find("New headline")[0];
        assert_eq!(reopened.font(h), "Helvetica-Bold");
        assert_eq!(reopened.text_box(h).ink, styled.ink);
        assert_eq!(reopened.find("Alpha").len(), 1);
        assert_eq!(reopened.doc.get_page_fonts(ids[1]).unwrap().len(), 1);
        assert_eq!(
            reopened.doc.get_page_content(ids[1]),
            index.doc.get_page_content(ids[1])
        );
        #[cfg(windows)]
        {
            let preview =
                crate::pdf_preview::render_edited_page(&changed.preview().unwrap(), 400).unwrap();
            let export = crate::pdf_preview::PdfSession::open(&out)
                .unwrap()
                .render_page(0, 400)
                .unwrap();
            assert!(preview.rgba == export.rgba);
            assert!(export
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[0] > 150 && p[1] < 75 && p[2] < 100));
        }
    }
}
