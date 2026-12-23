//! What the papers on the desk look like ([`DocumentSheet`]): the description of the project, and for each file a paper
//! with its thumbnail, or with what its kind looks like where there is none. Places are in meters from the upper left
//! corner.

use super::AboutLink;
use crate::badge::project_color;
use crate::board::paper::{FADED, INK, SOFT_INK, WHITE};
use crate::dates::weekday_and_day;
use crate::model::{DocumentKind, PaperContents, PaperSize, Presence, Project};
use crate::print::{Ink, Passage, Picture, Print, Side, arc};
use crate::wording::{length_text, status_name};
use filemar_core::tags::TagList;
use filemar_fs::listing::Ext;
use filemar_i18n::{t, tr_mark};
use filemar_ui_base::color::{RgbaExt as _, hex};
use filemar_ui_base::geom::{Rect, V2, v2};
use gpui::Rgba;
use std::f32::consts::{FRAC_PI_2, PI};
use std::hash::{DefaultHasher, Hash as _, Hasher as _};

const LINK: Rgba = hex(0x1565D8);
/// The strip with a file's name.
const LABEL: Rgba = hex(0x23262B);
/// The lines that stand for writing.
const WRITING: Rgba = hex(0x77777D);
pub(super) const FOLDER: Rgba = hex(0xE2B65A);

/// Whether the user holds a paper before their eyes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reading {
    /// It lies on the desk.
    Lying,
    InHand,
}

#[derive(Clone, Debug, Default)]
pub(super) struct DocumentSheet {
    pub(super) print: Print,
    links: Vec<(Rect, AboutLink)>,
}

impl DocumentSheet {
    pub(super) fn of(
        contents: &PaperContents<'_>,
        project: &Project,
        tags: &TagList,
        reading: Reading,
        picture: Option<Picture>,
    ) -> DocumentSheet {
        let size = extent(contents.size());
        match contents {
            PaperContents::About => about(project, project_color(project, tags), size, reading),
            PaperContents::File(file) => {
                let name = file.path().name().unwrap_or_default();
                let mut print = document(DocumentKind::of(file), &name, size, picture);
                label(&mut print, &name, size);
                if file.presence() == Presence::Missing {
                    print.fill(Rect::from_min_size(V2::ZERO, size), FADED);
                }
                DocumentSheet { print, links: Vec::new() }
            }
            PaperContents::Pile(kind, files) => {
                let top = contents.uppermost().and_then(|file| file.path().name()).unwrap_or_default();
                let mut print = document(*kind, &top, size, picture);
                label(&mut print, &format!("{} ({})", pile_name(*kind), files.len()), size);
                DocumentSheet { print, links: Vec::new() }
            }
        }
    }

    pub(super) fn link_at(&self, at: V2) -> Option<AboutLink> {
        self.links.iter().find(|(area, _)| area.contains(at)).map(|&(_, link)| link)
    }
}

pub(super) fn extent(size: PaperSize) -> V2 {
    v2(size.width, size.height)
}

fn pile_name(kind: DocumentKind) -> &'static str {
    t(match kind {
        DocumentKind::Text => tr_mark!("office.pile_texts"),
        DocumentKind::Table => tr_mark!("office.pile_tables"),
        DocumentKind::Plan => tr_mark!("office.pile_plans"),
        DocumentKind::Photo => tr_mark!("office.pile_photos"),
        DocumentKind::Folder => tr_mark!("office.pile_folders"),
        DocumentKind::Other => tr_mark!("office.pile_others"),
    })
}

/// The name under a document.
fn label(print: &mut Print, name: &str, size: V2) {
    const HEIGHT: f32 = 0.017;
    const WIDEST: f32 = 0.19;
    const BELOW: f32 = 0.001;
    let strip = v2(size.x.min(WIDEST), HEIGHT);
    let area = Rect::from_min_size(v2((size.x - strip.x) / 2.0, size.y - BELOW - strip.y), strip);
    print.fill(area, LABEL);
    let at = v2(area.center().x, area.top() + HEIGHT * 0.68);
    print.words(name, at, Side::Middle, Ink::printed(HEIGHT * 0.5, WHITE), strip.x - 0.006);
}

/// The description of a project; in the hand it leads to what can be changed.
fn about(project: &Project, color: Rgba, size: V2, reading: Reading) -> DocumentSheet {
    const HEAD: f32 = 0.044;
    const LEFT: f32 = 0.013;
    const VALUES: f32 = 0.07;
    const LINE: f32 = 0.014;
    const SMALL: f32 = 0.0088;
    const LINKS_TOP: f32 = 0.022;
    const DOT: f32 = 0.0036;
    let mut sheet = DocumentSheet::default();
    let print = &mut sheet.print;
    print.fill(Rect::from_min_size(V2::ZERO, size), WHITE);
    print.fill(Rect::from_min_size(V2::ZERO, v2(size.x, HEAD)), color);
    let name = Ink::strong(0.025, color.text_on());
    print.words(project.name.to_string(), v2(LEFT, 0.029), Side::Start, name, size.x - 2.0 * LEFT);
    let due = project.due.map_or_else(|| t("office.undated").to_owned(), weekday_and_day);
    let facts = [
        (t("office.about_status"), status_name(project.status).to_owned()),
        (t("office.about_due"), due),
        (t("office.about_times"), length_text(project.times.total())),
    ];
    let mut base = HEAD + 0.018;
    for (what, says) in facts {
        print.words(what, v2(LEFT, base), Side::Start, Ink::printed(SMALL, SOFT_INK), VALUES - LEFT - 0.003);
        print.words(says, v2(VALUES, base), Side::Start, Ink::strong(SMALL, INK), size.x - VALUES - LEFT);
        base += LINE;
    }
    base += 0.008;
    print.words(t("office.about_notes"), v2(LEFT, base), Side::Start, Ink::strong(0.0108, color), size.x - 2.0 * LEFT);
    let lines = Rect::from_min_max(v2(LEFT, base + 0.006), v2(size.x - LEFT, size.y - LINKS_TOP - 0.006));
    let notes = project.notes.iter().map(|note| Passage {
        text: note.as_str().to_owned(),
        ink: Ink::printed(0.0094, INK),
        lines: usize::MAX,
        struck: false,
        gap: 0.004,
    });
    print.bullets(lines, notes.collect(), DOT, color);
    if reading == Reading::InHand {
        let half = size.x / 2.0;
        print.fill(Rect::from_min_size(v2(LEFT, size.y - LINKS_TOP), v2(size.x - 2.0 * LEFT, 0.0005)), hex(0xC4C4CA));
        for (index, link) in AboutLink::ALL.into_iter().enumerate() {
            let area = Rect::from_min_size(v2(index as f32 * half, size.y - LINKS_TOP), v2(half, LINKS_TOP));
            let at = v2(area.center().x, area.top() + 0.0145);
            print.words(link.label(), at, Side::Middle, Ink::strong(0.0105, LINK), half - LEFT);
            sheet.links.push((area, link));
        }
    }
    sheet
}

/// A document of `kind` with its thumbnail, or as documents of its kind look.
fn document(kind: DocumentKind, name: &str, size: V2, picture: Option<Picture>) -> Print {
    let mut print = Print::default();
    let whole = Rect::from_min_size(V2::ZERO, size);
    print.fill(whole, WHITE);
    let title = Ext::split(name).0;
    match (kind, picture) {
        (DocumentKind::Folder, _) => folder(&mut print, whole),
        (DocumentKind::Photo, picture) => photo(&mut print, whole, picture),
        (_, Some(picture)) => print.image(whole, picture),
        (DocumentKind::Text, None) => text(&mut print, title, size),
        (DocumentKind::Table, None) => table(&mut print, title, size),
        (DocumentKind::Plan, None) => plan(&mut print, title, size),
        (DocumentKind::Other, None) => other(&mut print, name, title, size),
    }
    print
}

fn heading(print: &mut Print, title: &str, at: V2, size: V2) {
    print.words(title, at, Side::Start, Ink::strong(0.0145, INK), size.x - 2.0 * at.x);
}

/// Numbers from 0 to 1 that are always the same for one name, so that a document keeps its look.
struct Scribble(u64);

impl Scribble {
    fn of(name: &str) -> Scribble {
        let mut hasher = DefaultHasher::new();
        name.hash(&mut hasher);
        Scribble(hasher.finish() | 1)
    }

    fn next(&mut self) -> f32 {
        // Steps of a generator by George Marsaglia (xorshift64).
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}

fn text(print: &mut Print, title: &str, size: V2) {
    const LEFT: f32 = 0.022;
    const LINE: f32 = 0.0074;
    /// Lines of a paragraph with the empty one after it.
    const PARAGRAPH: usize = 7;
    heading(print, title, v2(LEFT, 0.04), size);
    let mut scribble = Scribble::of(title);
    let lines = ((size.y - 0.034 - 0.058) / LINE) as usize;
    for line in (0..lines).filter(|line| line % PARAGRAPH != PARAGRAPH - 1) {
        let is_last = line % PARAGRAPH == PARAGRAPH - 2;
        let part = if is_last { 0.35 + scribble.next() * 0.4 } else { 0.93 + scribble.next() * 0.07 };
        let bar = v2((size.x - 2.0 * LEFT) * part, 0.0025);
        print.fill(Rect::from_min_size(v2(LEFT, 0.058 + line as f32 * LINE), bar), WRITING);
    }
}

fn table(print: &mut Print, title: &str, size: V2) {
    const LEFT: f32 = 0.016;
    const TOP: f32 = 0.042;
    const ROW: f32 = 0.013;
    const ROWS: usize = 16;
    /// The right edges of the columns with numbers.
    const COLUMNS: [f32; 2] = [0.128, 0.188];
    heading(print, title, v2(LEFT, 0.03), size);
    let wide = size.x - 2.0 * LEFT;
    let mut scribble = Scribble::of(title);
    print.fill(Rect::from_min_size(v2(LEFT, TOP), v2(wide, ROW)), hex(0x1F7A45));
    for row in 0..ROWS {
        let y = TOP + (row + 1) as f32 * ROW;
        if row % 2 == 1 {
            print.fill(Rect::from_min_size(v2(LEFT, y), v2(wide, ROW)), hex(0xEEF5F0));
        }
        let entry = v2(0.04 + scribble.next() * 0.034, 0.0026);
        print.fill(Rect::from_min_size(v2(LEFT + 0.004, y + 0.005), entry), WRITING);
        for right in COLUMNS {
            let long = 0.008 + scribble.next() * 0.014;
            print.fill(Rect::from_min_size(v2(right - long, y + 0.005), v2(long, 0.0026)), WRITING);
        }
    }
    print.fill(Rect::from_min_size(v2(LEFT, TOP + (ROWS + 1) as f32 * ROW), v2(wide, 0.001)), INK);
}

/// A sheet with a border, a floor plan and a block with the title.
fn plan(print: &mut Print, title: &str, size: V2) {
    const EDGE: f32 = 0.008;
    const THIN: f32 = 0.0008;
    const WALL: f32 = 0.005;
    const DOOR: f32 = 0.052;
    const BLOCK: V2 = v2(0.092, 0.036);
    let whole = Rect::from_min_size(V2::ZERO, size);
    print.fill(whole, hex(0xFDFDFB));
    print.frame(Rect::from_min_max(whole.min + v2(EDGE, EDGE), whole.max - v2(EDGE, EDGE)), THIN, INK);
    let house = Rect::from_min_size(v2(0.06, 0.042), v2(0.23, 0.172));
    print.frame(house, WALL, INK);
    print.fill(Rect::from_min_size(house.min + v2(0.138, 0.0), v2(0.003, 0.105)), INK);
    // The opening of the door, its leaf and the way it swings.
    let hinge = v2(house.left() + 0.06, house.bottom() - WALL / 2.0);
    print.fill(Rect::from_min_size(hinge - v2(0.0, WALL / 2.0), v2(DOOR, WALL)), WHITE);
    print.line(hinge, hinge - v2(0.0, DOOR), THIN, INK);
    print.stroke(arc(hinge, DOOR, -FRAC_PI_2, 0.0), THIN, INK);
    for (x, y, long) in [(house.left(), 0.092, 0.05), (house.right() - WALL, 0.082, 0.06)] {
        print.fill(Rect::from_min_size(v2(x, y), v2(WALL, long)), hex(0x9FD0EE));
    }
    // The lines measures stand on.
    let (below, beside) = (house.bottom() + 0.018, house.right() + 0.02);
    print.line(v2(house.left(), below), v2(house.right(), below), THIN, LINK);
    print.line(v2(beside, house.top()), v2(beside, house.bottom()), THIN, LINK);
    let block = Rect::from_min_size(size - v2(EDGE, EDGE) - BLOCK, BLOCK);
    print.fill(block, WHITE);
    print.frame(block, THIN, INK);
    print.words(title, block.min + v2(0.005, 0.021), Side::Start, Ink::strong(0.01, INK), BLOCK.x - 0.01);
}

/// A print with a white edge.
fn photo(print: &mut Print, whole: Rect, picture: Option<Picture>) {
    const EDGE: f32 = 0.006;
    let area = Rect::from_min_max(whole.min + v2(EDGE, EDGE), whole.max - v2(EDGE, EDGE));
    match picture {
        Some(picture) => print.image(area, picture),
        None => no_picture(print, area),
    }
}

/// Stands in `area` for a picture that is not there: a landscape in gray.
pub(crate) fn no_picture(print: &mut Print, area: Rect) {
    let at = |x: f32, y: f32| area.min + v2(area.width() * x, area.height() * y);
    print.fill(area, hex(0xD9DEE4));
    print.shape(arc(at(0.76, 0.27), 0.011, 0.0, 2.0 * PI), hex(0xF4F6F8));
    print.shape(vec![at(0.0, 0.85), at(0.33, 0.35), at(0.66, 0.85)], hex(0x9BA5B0));
    print.shape(vec![at(0.4, 0.85), at(0.68, 0.5), at(1.0, 0.85)], hex(0x8793A0));
    print.fill(Rect::from_min_max(at(0.0, 0.85), at(1.0, 1.0)), hex(0x74808D));
}

/// The front of a cardboard folder.
fn folder(print: &mut Print, whole: Rect) {
    const CREASE: f32 = 0.012;
    const DARK: Rgba = hex(0xC79A40);
    print.fill(whole, FOLDER);
    print.frame(whole, 0.0008, DARK);
    print.fill(Rect::from_min_size(v2(whole.left() + CREASE, whole.top()), v2(0.0008, whole.height())), DARK);
}

/// Nothing one could read: what it is called and of what type it is.
fn other(print: &mut Print, name: &str, title: &str, size: V2) {
    const TYPE: Rgba = hex(0xB4B8BE);
    heading(print, title, v2(0.022, 0.04), size);
    if let Some(ext) = Ext::split(name).1 {
        let at = v2(size.x / 2.0, size.y * 0.55);
        print.words(ext.as_str().to_uppercase(), at, Side::Middle, Ink::strong(0.045, TYPE), size.x - 0.03);
    }
}
