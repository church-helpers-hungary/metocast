use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64_STANDARD};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use std::collections::HashMap;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::{Cursor, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use zip::ZipArchive;

const DEFAULT_WIDTH_EMU: i64 = 9_144_000;
const DEFAULT_HEIGHT_EMU: i64 = 6_858_000;
const EMU_PER_PT: f64 = 12_700.0;
/// Pictures at most this large are inlined as they are: re-encoding them saves too little.
const KEEP_MEDIA_BYTES: usize = 64 * 1024;
const MEDIA_JPEG_QUALITY: u8 = 85;

#[derive(Clone, Debug)]
struct Theme {
    colors: HashMap<String, String>,
    clr_map: HashMap<String, String>,
    /// The size a run without its own takes, by placeholder: "title" or "body".
    placeholder_sizes: HashMap<String, f64>,
}

impl Default for Theme {
    fn default() -> Self {
        let colors = HashMap::from([
            ("dk1".to_string(), "000000".to_string()),
            ("lt1".to_string(), "FFFFFF".to_string()),
            ("dk2".to_string(), "000000".to_string()),
            ("lt2".to_string(), "919191".to_string()),
            ("accent1".to_string(), "618FFD".to_string()),
            ("accent2".to_string(), "00AE00".to_string()),
            ("accent3".to_string(), "FFFFFF".to_string()),
            ("accent4".to_string(), "000000".to_string()),
            ("accent5".to_string(), "B7C6FE".to_string()),
            ("accent6".to_string(), "009D00".to_string()),
        ]);
        let clr_map = HashMap::from([
            ("bg1".to_string(), "lt1".to_string()),
            ("tx1".to_string(), "dk1".to_string()),
            ("bg2".to_string(), "lt2".to_string()),
            ("tx2".to_string(), "dk2".to_string()),
            ("accent1".to_string(), "accent1".to_string()),
            ("accent2".to_string(), "accent2".to_string()),
            ("accent3".to_string(), "accent3".to_string()),
            ("accent4".to_string(), "accent4".to_string()),
            ("accent5".to_string(), "accent5".to_string()),
            ("accent6".to_string(), "accent6".to_string()),
        ]);
        Self {
            colors,
            clr_map,
            placeholder_sizes: HashMap::new(),
        }
    }
}

impl Theme {
    fn resolve_scheme(&self, key: &str) -> String {
        let mapped = self.clr_map.get(key).map(String::as_str).unwrap_or(key);
        self.colors
            .get(mapped)
            .or_else(|| self.colors.get(key))
            .cloned()
            .unwrap_or_else(|| {
                if key == "bg1" || key == "lt1" {
                    "FFFFFF".to_string()
                } else {
                    "000000".to_string()
                }
            })
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Rect {
    x: i64,
    y: i64,
    w: i64,
    h: i64,
}

#[derive(Clone, Debug)]
struct RunStyle {
    size_pt: f64,
    fill: String,
    bold: bool,
    italic: bool,
    font_family: String,
}

impl Default for RunStyle {
    fn default() -> Self {
        Self {
            size_pt: 28.0,
            fill: "FFFFFF".to_string(),
            bold: true,
            italic: false,
            font_family: "Calibri".to_string(),
        }
    }
}

#[derive(Clone, Debug)]
struct TextRun {
    text: String,
    style: RunStyle,
}

#[derive(Clone, Debug)]
struct TextLine {
    align: Align,
    runs: Vec<TextRun>,
}

#[derive(Clone, Copy, Debug)]
enum Align {
    Left,
    Center,
    Right,
    Justify,
}

impl Align {
    fn from_ppt(raw: &str) -> Self {
        match raw {
            "ctr" => Self::Center,
            "r" => Self::Right,
            "just" | "dist" => Self::Justify,
            _ => Self::Left,
        }
    }
}

#[derive(Clone, Debug)]
struct TextBox {
    rect: Rect,
    lines: Vec<TextLine>,
    body_anchor: BodyAnchor,
    fill: Option<String>,
}

#[derive(Clone, Copy, Debug, Default)]
enum BodyAnchor {
    #[default]
    Top,
    Center,
    Bottom,
}

impl BodyAnchor {
    fn from_ppt(raw: &str) -> Self {
        match raw {
            "ctr" => Self::Center,
            "b" => Self::Bottom,
            _ => Self::Top,
        }
    }
}

#[derive(Clone, Debug)]
struct ImageBox {
    rect: Rect,
    href: String,
}

#[derive(Clone, Debug)]
enum SvgItem {
    Text(TextBox),
    Image(ImageBox),
    Rect { rect: Rect, fill: String },
}

#[derive(Clone, Debug, Default)]
struct ShapeState {
    rect: Rect,
    fill: Option<String>,
    no_fill: bool,
    lines: Vec<TextLine>,
    body_anchor: BodyAnchor,
}

#[derive(Clone, Debug, Default)]
struct PicState {
    rect: Rect,
    embed_id: Option<String>,
}

#[derive(Debug)]
pub struct InlineSvgDeck {
    pub slides: Vec<InlineSvgSlide>,
    pub width_emu: u64,
    pub height_emu: u64,
}

#[derive(Debug)]
pub struct InlineSvgSlide {
    pub index: u32,
    pub svg: String,
    pub width_px: u32,
    pub height_px: u32,
}

pub fn convert_pptx_to_inline_svg(
    input: &Path,
) -> Result<InlineSvgDeck, Box<dyn std::error::Error>> {
    let file = fs::File::open(input)?;
    let mut archive = ZipArchive::new(file)?;

    let mut theme = Theme::default();
    if let Some(bytes) = read_zip_entry_optional(&mut archive, "ppt/theme/theme1.xml")? {
        theme.colors.extend(parse_theme_colors(&bytes)?);
    }
    if let Some(bytes) = read_zip_entry_optional(&mut archive, "ppt/slideMasters/slideMaster1.xml")?
    {
        theme.clr_map.extend(parse_clr_map(&bytes)?);
        theme.placeholder_sizes = parse_master_sizes(&bytes)?;
    }

    let background = read_zip_entry_optional(&mut archive, "ppt/slideMasters/slideMaster1.xml")?
        .and_then(|bytes| parse_background(&bytes, &theme).ok().flatten())
        .unwrap_or_else(|| "000000".to_string());
    eprintln!(
        "[svg-gen] theme: dk1={:?} lt1={:?} tx1-resolves={:?} bg=#{background}",
        theme.colors.get("dk1"),
        theme.colors.get("lt1"),
        theme.resolve_scheme("tx1"),
    );

    let (width, height) = read_zip_entry_optional(&mut archive, "ppt/presentation.xml")?
        .map(|bytes| parse_slide_size(&bytes).unwrap_or((DEFAULT_WIDTH_EMU, DEFAULT_HEIGHT_EMU)))
        .unwrap_or((DEFAULT_WIDTH_EMU, DEFAULT_HEIGHT_EMU));
    let (width_px, height_px) = svg_pixel_size(width, height);
    let media_data_uris = read_media_data_uris(&mut archive, width_px, height_px)?;
    let slide_names = slide_entry_names(&mut archive, input)?;

    let flatten_options = flatten_options();

    let mut slides = Vec::with_capacity(slide_names.len());
    for (idx, slide_name) in slide_names.iter().enumerate() {
        let slide_xml = read_zip_entry(&mut archive, slide_name)?;
        let rels_name = slide_name.replace("ppt/slides/", "ppt/slides/_rels/") + ".rels";
        let rels = read_zip_entry_optional(&mut archive, &rels_name)?
            .map(|bytes| parse_relationships(&bytes).unwrap_or_default())
            .unwrap_or_default();
        // A slide's own background wins over its layout's, which wins over the master's.
        let layout = rels
            .values()
            .find(|target| target.contains("slideLayout"))
            .map(|target| resolve_zip_path("ppt/slides", target));
        let layout_xml = match layout {
            Some(name) => read_zip_entry_optional(&mut archive, &name)?,
            None => None,
        };
        let slide_background = parse_background(&slide_xml, &theme)
            .ok()
            .flatten()
            .or_else(|| {
                parse_background(layout_xml.as_ref()?, &theme)
                    .ok()
                    .flatten()
            })
            .unwrap_or_else(|| background.clone());
        // Sizes inherit like backgrounds: slide over layout over master.
        let mut slide_theme = theme.clone();
        if let Some(bytes) = &layout_xml {
            slide_theme
                .placeholder_sizes
                .extend(parse_placeholder_sizes(bytes)?);
        }
        slide_theme
            .placeholder_sizes
            .extend(parse_placeholder_sizes(&slide_xml)?);
        let items = parse_slide(&slide_xml, &rels, &slide_theme, Some(&media_data_uris))?;
        let svg =
            render_and_flatten_slide(width, height, &slide_background, &items, flatten_options);
        slides.push(InlineSvgSlide {
            index: idx as u32 + 1,
            svg,
            width_px,
            height_px,
        });
    }

    Ok(InlineSvgDeck {
        slides,
        width_emu: width.max(1) as u64,
        height_emu: height.max(1) as u64,
    })
}
fn read_media_data_uris(
    archive: &mut ZipArchive<fs::File>,
    max_width: u32,
    max_height: u32,
) -> Result<HashMap<String, String>, Box<dyn std::error::Error>> {
    let mut media = HashMap::new();
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let name = entry.name().to_string();
        if !name.starts_with("ppt/media/") || name.ends_with('/') {
            continue;
        }

        let Some(mime) = mime_for_zip_path(&name) else {
            continue;
        };
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes)?;
        let (mime, bytes) = shrink_media(&name, mime, bytes, max_width, max_height);
        media.insert(
            name,
            format!("data:{mime};base64,{}", BASE64_STANDARD.encode(bytes)),
        );
    }
    Ok(media)
}

/// Every picture is inlined into each slide that shows it, and the whole deck travels to every
/// device as one WebSocket message, so a camera photo must not go out at full size. No picture
/// needs more pixels than the slide it is drawn on: scale it down to fit the slide, and store an
/// opaque one as JPEG. The original is kept when it is small, cannot be decoded, is a GIF (which
/// may be animated) or an SVG, or when the result would not be smaller.
fn shrink_media(
    name: &str,
    mime: &'static str,
    bytes: Vec<u8>,
    max_width: u32,
    max_height: u32,
) -> (&'static str, Vec<u8>) {
    let format = match mime {
        "image/png" => image::ImageFormat::Png,
        "image/jpeg" => image::ImageFormat::Jpeg,
        "image/bmp" => image::ImageFormat::Bmp,
        "image/webp" => image::ImageFormat::WebP,
        _ => return (mime, bytes),
    };
    if bytes.len() <= KEEP_MEDIA_BYTES {
        return (mime, bytes);
    }
    let decoded = match image::load_from_memory_with_format(&bytes, format) {
        Ok(decoded) => decoded,
        Err(err) => {
            eprintln!("[svg-gen] cannot decode {name}, inlining it unchanged: {err}");
            return (mime, bytes);
        }
    };
    let fitted = if decoded.width() > max_width || decoded.height() > max_height {
        decoded.resize(
            max_width,
            max_height,
            image::imageops::FilterType::CatmullRom,
        )
    } else {
        decoded
    };

    let encoded = if is_opaque(&fitted) {
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, MEDIA_JPEG_QUALITY)
            .encode_image(&fitted.to_rgb8())
            .map(|()| ("image/jpeg", out))
    } else {
        let mut out = Cursor::new(Vec::new());
        fitted
            .write_to(&mut out, image::ImageFormat::Png)
            .map(|()| ("image/png", out.into_inner()))
    };
    match encoded {
        Ok((new_mime, new_bytes)) if new_bytes.len() < bytes.len() => (new_mime, new_bytes),
        Ok(_) => (mime, bytes),
        Err(err) => {
            eprintln!("[svg-gen] cannot re-encode {name}, inlining it unchanged: {err}");
            (mime, bytes)
        }
    }
}

fn is_opaque(image: &image::DynamicImage) -> bool {
    !image.color().has_alpha() || image.to_rgba8().pixels().all(|pixel| pixel.0[3] == u8::MAX)
}

fn mime_for_zip_path(path: &str) -> Option<&'static str> {
    match Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => Some("image/png"),
        Some("jpg") | Some("jpeg") => Some("image/jpeg"),
        Some("gif") => Some("image/gif"),
        Some("bmp") => Some("image/bmp"),
        Some("webp") => Some("image/webp"),
        Some("svg") => Some("image/svg+xml"),
        _ => None,
    }
}

/// The deck's slides in presentation order, or by file number when the deck has no usable list.
pub(super) fn slide_entry_names(
    archive: &mut ZipArchive<fs::File>,
    deck: &Path,
) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    match listed_slide_names(archive, deck) {
        Ok(names) if !names.is_empty() => return Ok(names),
        Ok(_) => {}
        Err(error) => {
            tracing::warn!(deck = %deck.display(), %error, "cannot read the deck's slide list, ordering its slides by file number");
        }
    }
    let mut names = Vec::new();
    for i in 0..archive.len() {
        let entry = archive.by_index(i)?;
        let name = entry.name();
        if name.starts_with("ppt/slides/")
            && name.ends_with(".xml")
            && !name.contains("_rels")
            && slide_number(name).is_some()
        {
            names.push(name.to_string());
        }
    }
    names.sort_by_key(|name| slide_number(name).unwrap_or(0));
    Ok(names)
}

/// The slides `ppt/presentation.xml` lists, in its order; empty when it lists none.
fn listed_slide_names(
    archive: &mut ZipArchive<fs::File>,
    deck: &Path,
) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let Some(presentation) = read_zip_entry_optional(archive, "ppt/presentation.xml")? else {
        return Ok(Vec::new());
    };
    let Some(rels) = read_zip_entry_optional(archive, "ppt/_rels/presentation.xml.rels")? else {
        return Ok(Vec::new());
    };
    let rels = parse_relationships(&rels)?;
    let mut names = Vec::new();
    for id in parse_slide_ids(&presentation)? {
        let target = rels.get(&id).map(|target| resolve_zip_path("ppt", target));
        // Part names ignore case (OPC), zip entry names do not.
        let entry = target.as_ref().and_then(|target| {
            archive
                .file_names()
                .find(|name| name.eq_ignore_ascii_case(target))
        });
        match entry {
            Some(name) => names.push(name.to_string()),
            None => {
                tracing::warn!(deck = %deck.display(), %id, ?target, "the deck lists a slide it does not contain, leaving it out");
            }
        }
    }
    Ok(names)
}

/// The relationship ids in `p:sldIdLst`, in order.
fn parse_slide_ids(xml: &[u8]) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut ids = Vec::new();
    loop {
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) | Event::Empty(e) if local_name(e.name().into_inner()) == b"sldId" => {
                // `id` and `r:id` share a local name, so match the prefixed one.
                ids.extend(
                    e.attributes()
                        .flatten()
                        .filter(|attr| attr.key.into_inner().ends_with(b":id"))
                        .map(|attr| String::from_utf8_lossy(attr.value.as_ref()).to_string()),
                );
            }
            Event::Eof => return Ok(ids),
            _ => {}
        }
        buf.clear();
    }
}

fn slide_number(name: &str) -> Option<u32> {
    Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .and_then(|s| s.strip_prefix("slide"))
        .and_then(|n| n.parse::<u32>().ok())
}

fn read_zip_entry(
    archive: &mut ZipArchive<fs::File>,
    name: &str,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut entry = archive.by_name(name)?;
    let mut bytes = Vec::new();
    entry.read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn read_zip_entry_optional(
    archive: &mut ZipArchive<fs::File>,
    name: &str,
) -> Result<Option<Vec<u8>>, Box<dyn std::error::Error>> {
    match archive.by_name(name) {
        Ok(mut entry) => {
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes)?;
            Ok(Some(bytes))
        }
        Err(zip::result::ZipError::FileNotFound) => Ok(None),
        Err(err) => Err(err.into()),
    }
}

fn parse_slide_size(xml: &[u8]) -> Result<(i64, i64), Box<dyn std::error::Error>> {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) | Event::Empty(e) if local_name(e.name().into_inner()) == b"sldSz" => {
                let cx = attr_i64(&e, b"cx").unwrap_or(DEFAULT_WIDTH_EMU);
                let cy = attr_i64(&e, b"cy").unwrap_or(DEFAULT_HEIGHT_EMU);
                return Ok((cx, cy));
            }
            Event::Eof => return Ok((DEFAULT_WIDTH_EMU, DEFAULT_HEIGHT_EMU)),
            _ => {}
        }
        buf.clear();
    }
}

fn parse_theme_colors(xml: &[u8]) -> Result<HashMap<String, String>, Box<dyn std::error::Error>> {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut current_slot: Option<String> = None;
    let mut colors = HashMap::new();
    let mut in_main_scheme = false;
    let mut saw_main_scheme = false;
    loop {
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) => {
                let name = local_name(e.name().into_inner());
                if name == b"clrScheme" && !saw_main_scheme {
                    in_main_scheme = true;
                    saw_main_scheme = true;
                } else if in_main_scheme && is_theme_color_slot(name) {
                    current_slot = Some(String::from_utf8_lossy(name).to_string());
                } else if in_main_scheme && name == b"srgbClr" {
                    if let (Some(slot), Some(color)) =
                        (current_slot.as_ref(), attr_value(&e, b"val"))
                    {
                        colors.insert(slot.clone(), color);
                    }
                } else if in_main_scheme
                    && name == b"sysClr"
                    && let (Some(slot), Some(color)) =
                        (current_slot.as_ref(), attr_value(&e, b"lastClr"))
                {
                    colors.insert(slot.clone(), color);
                }
            }
            Event::Empty(e) => {
                let name = local_name(e.name().into_inner());
                if in_main_scheme && name == b"srgbClr" {
                    if let (Some(slot), Some(color)) =
                        (current_slot.as_ref(), attr_value(&e, b"val"))
                    {
                        colors.insert(slot.clone(), color);
                    }
                } else if in_main_scheme
                    && name == b"sysClr"
                    && let (Some(slot), Some(color)) =
                        (current_slot.as_ref(), attr_value(&e, b"lastClr"))
                {
                    colors.insert(slot.clone(), color);
                }
            }
            Event::End(e) => {
                let name = local_name(e.name().into_inner());
                if name == b"clrScheme" && in_main_scheme {
                    in_main_scheme = false;
                    current_slot = None;
                } else if current_slot
                    .as_deref()
                    .is_some_and(|slot| name == slot.as_bytes())
                {
                    current_slot = None;
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    Ok(colors)
}

fn is_theme_color_slot(name: &[u8]) -> bool {
    matches!(
        name,
        b"dk1"
            | b"lt1"
            | b"dk2"
            | b"lt2"
            | b"accent1"
            | b"accent2"
            | b"accent3"
            | b"accent4"
            | b"accent5"
            | b"accent6"
            | b"hlink"
            | b"folHlink"
    )
}

fn parse_clr_map(xml: &[u8]) -> Result<HashMap<String, String>, Box<dyn std::error::Error>> {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) | Event::Empty(e) if local_name(e.name().into_inner()) == b"clrMap" => {
                let mut map = HashMap::new();
                for key in [
                    b"bg1".as_slice(),
                    b"tx1",
                    b"bg2",
                    b"tx2",
                    b"accent1",
                    b"accent2",
                    b"accent3",
                    b"accent4",
                    b"accent5",
                    b"accent6",
                    b"hlink",
                    b"folHlink",
                ] {
                    if let Some(value) = attr_value(&e, key) {
                        map.insert(String::from_utf8_lossy(key).to_string(), value);
                    }
                }
                return Ok(map);
            }
            Event::Eof => return Ok(HashMap::new()),
            _ => {}
        }
        buf.clear();
    }
}

fn parse_background(
    xml: &[u8],
    theme: &Theme,
) -> Result<Option<String>, Box<dyn std::error::Error>> {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut in_bg = false;
    loop {
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) => {
                let name = local_name(e.name().into_inner());
                if name == b"bg" {
                    in_bg = true;
                } else if in_bg && name == b"srgbClr" {
                    return Ok(attr_value(&e, b"val"));
                } else if in_bg && name == b"sysClr" {
                    return Ok(attr_value(&e, b"lastClr"));
                } else if in_bg
                    && name == b"schemeClr"
                    && let Some(value) = attr_value(&e, b"val")
                {
                    return Ok(Some(theme.resolve_scheme(&value)));
                }
            }
            Event::Empty(e) => {
                let name = local_name(e.name().into_inner());
                if in_bg && name == b"srgbClr" {
                    return Ok(attr_value(&e, b"val"));
                } else if in_bg && name == b"sysClr" {
                    return Ok(attr_value(&e, b"lastClr"));
                } else if in_bg
                    && name == b"schemeClr"
                    && let Some(value) = attr_value(&e, b"val")
                {
                    return Ok(Some(theme.resolve_scheme(&value)));
                }
            }
            Event::End(e) if local_name(e.name().into_inner()) == b"bg" => {
                in_bg = false;
            }
            Event::Eof => return Ok(None),
            _ => {}
        }
        buf.clear();
    }
}

/// The title and body sizes in a master's text styles.
fn parse_master_sizes(xml: &[u8]) -> Result<HashMap<String, f64>, Box<dyn std::error::Error>> {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut sizes = HashMap::new();
    let mut style = None;
    let mut in_level_one = false;
    loop {
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) => match local_name(e.name().into_inner()) {
                b"titleStyle" => style = Some("title"),
                b"bodyStyle" => style = Some("body"),
                b"lvl1pPr" => in_level_one = true,
                b"defRPr" if in_level_one => insert_size(&mut sizes, style, &e),
                _ => {}
            },
            Event::Empty(e) if in_level_one && local_name(e.name().into_inner()) == b"defRPr" => {
                insert_size(&mut sizes, style, &e);
            }
            Event::End(e) => match local_name(e.name().into_inner()) {
                b"titleStyle" | b"bodyStyle" => style = None,
                b"lvl1pPr" => in_level_one = false,
                _ => {}
            },
            Event::Eof => return Ok(sizes),
            _ => {}
        }
        buf.clear();
    }
}

/// The sizes a layout's or slide's placeholders set in their own list styles.
fn parse_placeholder_sizes(xml: &[u8]) -> Result<HashMap<String, f64>, Box<dyn std::error::Error>> {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut sizes = HashMap::new();
    let mut placeholder = None;
    let mut in_list_style_level = false;
    loop {
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) | Event::Empty(e) if local_name(e.name().into_inner()) == b"ph" => {
                placeholder = placeholder_kind(&e);
            }
            Event::Start(e) => match local_name(e.name().into_inner()) {
                b"sp" => placeholder = None,
                b"lvl1pPr" => in_list_style_level = true,
                b"defRPr" if in_list_style_level => insert_size(&mut sizes, placeholder, &e),
                _ => {}
            },
            Event::Empty(e)
                if in_list_style_level && local_name(e.name().into_inner()) == b"defRPr" =>
            {
                insert_size(&mut sizes, placeholder, &e);
            }
            Event::End(e) if local_name(e.name().into_inner()) == b"lvl1pPr" => {
                in_list_style_level = false;
            }
            Event::Eof => return Ok(sizes),
            _ => {}
        }
        buf.clear();
    }
}

fn insert_size(sizes: &mut HashMap<String, f64>, kind: Option<&str>, e: &BytesStart<'_>) {
    if let (Some(kind), Some(size)) = (
        kind,
        attr_value(e, b"sz").and_then(|v| v.parse::<f64>().ok()),
    ) {
        sizes.insert(kind.to_string(), size / 100.0);
    }
}

/// Date, footer and slide number placeholders have sizes of their own, so they inherit nothing here.
fn placeholder_kind(e: &BytesStart<'_>) -> Option<&'static str> {
    match attr_value(e, b"type").as_deref() {
        Some("title" | "ctrTitle") => Some("title"),
        Some("dt" | "ftr" | "sldNum") => None,
        _ => Some("body"),
    }
}

fn parse_relationships(xml: &[u8]) -> Result<HashMap<String, String>, Box<dyn std::error::Error>> {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut rels = HashMap::new();
    loop {
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) | Event::Empty(e)
                if local_name(e.name().into_inner()) == b"Relationship" =>
            {
                if let (Some(id), Some(target)) = (attr_value(&e, b"Id"), attr_value(&e, b"Target"))
                {
                    rels.insert(id, target);
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    Ok(rels)
}

fn parse_slide(
    xml: &[u8],
    rels: &HashMap<String, String>,
    theme: &Theme,
    media_data_uris: Option<&HashMap<String, String>>,
) -> Result<Vec<SvgItem>, Box<dyn std::error::Error>> {
    let mut reader = Reader::from_reader(xml);
    let mut buf = Vec::new();
    let mut items = Vec::new();

    let mut shape: Option<ShapeState> = None;
    let mut pic: Option<PicState> = None;
    let mut in_text = false;
    let mut in_rpr = false;
    // Inside a run's outline or shadow, whose colours aren't the text's.
    let mut rpr_decoration_depth = 0_u32;
    let mut in_text_value = false;
    let mut text_value = String::new();
    let mut current_style = RunStyle::default();
    let mut shape_size_pt = current_style.size_pt;
    // PowerPoint's shrink-to-fit, which scales every run in the shape.
    let mut font_scale = 1.0;
    let mut editing_style: Option<RunStyle> = None;
    let mut para_align = Align::Left;
    let mut line_runs: Vec<TextRun> = Vec::new();

    loop {
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) => {
                let name = local_name(e.name().into_inner());
                match name {
                    b"sp" => {
                        shape = Some(ShapeState::default());
                        shape_size_pt = RunStyle::default().size_pt;
                        font_scale = 1.0;
                        current_style.size_pt = shape_size_pt;
                    }
                    b"ph" => {
                        if let Some(size) =
                            placeholder_kind(&e).and_then(|kind| theme.placeholder_sizes.get(kind))
                        {
                            shape_size_pt = *size;
                            current_style.size_pt = shape_size_pt;
                        }
                    }
                    b"normAutofit" if in_text => {
                        font_scale = fit_scale(&e);
                        current_style.size_pt = shape_size_pt * font_scale;
                    }
                    b"pic" => pic = Some(PicState::default()),
                    b"txBody" => in_text = true,
                    b"bodyPr" if in_text => {
                        if let Some(anchor) = attr_value(&e, b"anchor")
                            && let Some(s) = shape.as_mut()
                        {
                            s.body_anchor = BodyAnchor::from_ppt(&anchor);
                        }
                    }
                    b"p" if in_text => {
                        para_align = Align::Left;
                        line_runs.clear();
                    }
                    b"br" if in_text => {
                        push_line(&mut shape, para_align, &mut line_runs);
                    }
                    b"pPr" if in_text => {
                        if let Some(algn) = attr_value(&e, b"algn") {
                            para_align = Align::from_ppt(&algn);
                        }
                    }
                    b"rPr" if in_text => {
                        in_rpr = true;
                        let mut style = current_style.clone();
                        style.size_pt = attr_value(&e, b"sz")
                            .and_then(|v| v.parse::<f64>().ok())
                            .map_or(shape_size_pt, |sz| sz / 100.0)
                            * font_scale;
                        if let Some(bold) = attr_value(&e, b"b") {
                            style.bold = bold == "1" || bold.eq_ignore_ascii_case("true");
                        }
                        if let Some(italic) = attr_value(&e, b"i") {
                            style.italic = italic == "1" || italic.eq_ignore_ascii_case("true");
                        }
                        editing_style = Some(style);
                    }
                    b"t" if in_text => {
                        in_text_value = true;
                        text_value.clear();
                    }
                    b"ln" | b"effectLst" | b"effectDag" | b"highlight" if in_rpr => {
                        rpr_decoration_depth += 1;
                    }
                    _ => handle_common_start(
                        &e,
                        name,
                        &mut shape,
                        &mut pic,
                        (in_text, in_rpr && rpr_decoration_depth == 0),
                        &mut editing_style,
                        theme,
                    ),
                }
            }
            Event::Empty(e) => {
                let name = local_name(e.name().into_inner());
                match name {
                    b"ph" => {
                        if let Some(size) =
                            placeholder_kind(&e).and_then(|kind| theme.placeholder_sizes.get(kind))
                        {
                            shape_size_pt = *size;
                            current_style.size_pt = shape_size_pt;
                        }
                    }
                    b"normAutofit" if in_text => {
                        font_scale = fit_scale(&e);
                        current_style.size_pt = shape_size_pt * font_scale;
                    }
                    b"bodyPr" if in_text => {
                        if let Some(anchor) = attr_value(&e, b"anchor")
                            && let Some(s) = shape.as_mut()
                        {
                            s.body_anchor = BodyAnchor::from_ppt(&anchor);
                        }
                    }
                    b"pPr" if in_text => {
                        if let Some(algn) = attr_value(&e, b"algn") {
                            para_align = Align::from_ppt(&algn);
                        }
                    }
                    b"br" if in_text => {
                        push_line(&mut shape, para_align, &mut line_runs);
                    }
                    b"rPr" if in_text => {
                        let mut style = current_style.clone();
                        style.size_pt = attr_value(&e, b"sz")
                            .and_then(|v| v.parse::<f64>().ok())
                            .map_or(shape_size_pt, |sz| sz / 100.0)
                            * font_scale;
                        if let Some(bold) = attr_value(&e, b"b") {
                            style.bold = bold == "1" || bold.eq_ignore_ascii_case("true");
                        }
                        if let Some(italic) = attr_value(&e, b"i") {
                            style.italic = italic == "1" || italic.eq_ignore_ascii_case("true");
                        }
                        current_style = style;
                    }
                    _ => handle_common_start(
                        &e,
                        name,
                        &mut shape,
                        &mut pic,
                        (in_text, in_rpr && rpr_decoration_depth == 0),
                        &mut editing_style,
                        theme,
                    ),
                }
            }
            Event::Text(e) if in_text_value => {
                let decoded = e.decode()?;
                let unescaped = quick_xml::escape::unescape(&decoded)
                    .map(|c| c.into_owned())
                    .unwrap_or_else(|_| decoded.into_owned());
                text_value.push_str(&unescaped);
            }
            Event::End(e) => {
                let name = local_name(e.name().into_inner());
                match name {
                    b"t" => {
                        if !text_value.is_empty() {
                            line_runs.push(TextRun {
                                text: text_value.clone(),
                                style: current_style.clone(),
                            });
                        }
                        in_text_value = false;
                        text_value.clear();
                    }
                    b"ln" | b"effectLst" | b"effectDag" | b"highlight" if in_rpr => {
                        rpr_decoration_depth -= 1;
                    }
                    b"rPr" if in_rpr => {
                        if let Some(style) = editing_style.take() {
                            current_style = style;
                        }
                        in_rpr = false;
                    }
                    b"p" if in_text => {
                        push_line(&mut shape, para_align, &mut line_runs);
                    }
                    b"txBody" => in_text = false,
                    b"sp" => {
                        if let Some(s) = shape.take() {
                            if !s.no_fill
                                && let Some(fill) = s.fill.clone()
                            {
                                items.push(SvgItem::Rect { rect: s.rect, fill });
                            }
                            if !s.lines.is_empty() {
                                items.push(SvgItem::Text(TextBox {
                                    rect: s.rect,
                                    lines: s.lines,
                                    body_anchor: s.body_anchor,
                                    fill: if s.no_fill { None } else { s.fill },
                                }));
                            }
                        }
                    }
                    b"pic" => {
                        if let Some(p) = pic.take()
                            && let Some(id) = p.embed_id
                            && let Some(target) = rels.get(&id)
                            && let Some(href) =
                                image_href_for_target("ppt/slides", target, media_data_uris)
                        {
                            items.push(SvgItem::Image(ImageBox { rect: p.rect, href }));
                        }
                    }
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }

    Ok(items)
}

fn fit_scale(e: &BytesStart<'_>) -> f64 {
    attr_value(e, b"fontScale")
        .and_then(|v| v.parse::<f64>().ok())
        .map_or(1.0, |scale| scale / 100_000.0)
}

fn handle_common_start(
    e: &BytesStart<'_>,
    name: &[u8],
    shape: &mut Option<ShapeState>,
    pic: &mut Option<PicState>,
    text_context: (bool, bool),
    editing_style: &mut Option<RunStyle>,
    theme: &Theme,
) {
    let (in_text, in_rpr) = text_context;
    match name {
        b"off" => {
            let x = attr_i64(e, b"x").unwrap_or(0);
            let y = attr_i64(e, b"y").unwrap_or(0);
            if let Some(s) = shape.as_mut() {
                s.rect.x = x;
                s.rect.y = y;
            }
            if let Some(p) = pic.as_mut() {
                p.rect.x = x;
                p.rect.y = y;
            }
        }
        b"ext" => {
            let w = attr_i64(e, b"cx").unwrap_or(0);
            let h = attr_i64(e, b"cy").unwrap_or(0);
            if let Some(s) = shape.as_mut() {
                s.rect.w = w;
                s.rect.h = h;
            }
            if let Some(p) = pic.as_mut() {
                p.rect.w = w;
                p.rect.h = h;
            }
        }
        b"noFill" if shape.is_some() && !in_text => {
            if let Some(s) = shape.as_mut() {
                s.no_fill = true;
                s.fill = None;
            }
        }
        b"srgbClr" => {
            if let Some(color) = attr_value(e, b"val") {
                if in_rpr {
                    if let Some(style) = editing_style.as_mut() {
                        style.fill = color;
                    }
                } else if !in_text && let Some(s) = shape.as_mut() {
                    s.fill = Some(color);
                }
            }
        }
        b"schemeClr" => {
            if let Some(value) = attr_value(e, b"val") {
                let color = theme.resolve_scheme(&value);
                if in_rpr {
                    if let Some(style) = editing_style.as_mut() {
                        style.fill = color;
                    }
                } else if !in_text && let Some(s) = shape.as_mut() {
                    s.fill = Some(color);
                }
            }
        }
        b"latin" | b"cs" | b"ea" if in_rpr => {
            if let Some(typeface) = attr_value(e, b"typeface")
                && !typeface.starts_with('+')
                && !typeface.is_empty()
                && let Some(style) = editing_style.as_mut()
            {
                style.font_family = typeface;
            }
        }
        b"blip" => {
            if let Some(embed) = attr_value(e, b"embed")
                && let Some(p) = pic.as_mut()
            {
                p.embed_id = Some(embed);
            }
        }
        _ => {}
    }
}

fn push_line(shape: &mut Option<ShapeState>, align: Align, runs: &mut Vec<TextRun>) {
    if runs.iter().any(|run| !run.text.trim().is_empty()) {
        if let Some(s) = shape.as_mut() {
            s.lines.push(TextLine {
                align,
                runs: std::mem::take(runs),
            });
        }
    } else {
        runs.clear();
    }
}

fn image_href_for_target(
    base_dir: &str,
    target: &str,
    media_data_uris: Option<&HashMap<String, String>>,
) -> Option<String> {
    if target.starts_with("http://") || target.starts_with("https://") {
        return None;
    }

    let resolved = resolve_zip_path(base_dir, target);
    if let Some(media) = media_data_uris {
        return media.get(&resolved).cloned();
    }

    Path::new(target)
        .file_name()
        .map(|file_name| format!("../media/{}", escape_attr(&file_name.to_string_lossy())))
}

pub(crate) fn flatten_options() -> &'static usvg::Options<'static> {
    static OPTIONS: OnceLock<usvg::Options<'static>> = OnceLock::new();
    OPTIONS.get_or_init(|| {
        let mut options = usvg::Options::default();
        options.fontdb_mut().load_system_fonts();
        options.font_family = "Helvetica".to_string();
        options
    })
}

pub(crate) fn flatten_text_to_paths(svg: &str, options: &usvg::Options) -> String {
    match usvg::Tree::from_data(svg.as_bytes(), options) {
        Ok(tree) => tree.to_string(&usvg::WriteOptions::default()),
        Err(err) => {
            eprintln!("[svg-gen] text-to-path flatten failed, sending text SVG: {err}");
            svg.to_string()
        }
    }
}

/// Flattens only `<text>` shapes through `usvg` while keeping `<image>` data URIs untouched,
/// so `usvg` never decodes and re-encodes multi-megabyte slide photos on every slide. Each shape
/// stays where the slide stacks it.
fn render_and_flatten_slide(
    width: i64,
    height: i64,
    background: &str,
    items: &[SvgItem],
    options: &usvg::Options,
) -> String {
    let (pixel_width, pixel_height) = svg_pixel_size(width, height);
    let sx = pixel_width as f64 / width.max(1) as f64;
    let sy = pixel_height as f64 / height.max(1) as f64;
    let header = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" viewBox=\"0 0 {pixel_width} {pixel_height}\" width=\"{pixel_width}\" height=\"{pixel_height}\">\n"
    );
    let mut svg = header.clone();
    svg.push_str(&format!(
        "<rect x=\"0\" y=\"0\" width=\"{pixel_width}\" height=\"{pixel_height}\" fill=\"#{}\"/>\n",
        escape_attr(background)
    ));
    for item in items {
        match item {
            SvgItem::Rect { rect, fill } => render_rect(&mut svg, rect, fill, sx, sy),
            SvgItem::Image(image) => render_image(&mut svg, image, sx, sy),
            SvgItem::Text(text) => {
                let mut text_only = header.clone();
                render_text_box(&mut text_only, text, sx, sy);
                text_only.push_str("</svg>\n");
                svg.push_str(svg_inner_body(&flatten_text_to_paths(&text_only, options)));
            }
        }
    }
    svg.push_str("\n</svg>\n");
    svg
}

fn svg_inner_body(svg: &str) -> &str {
    let start = svg
        .find("<svg")
        .and_then(|s| svg[s..].find('>').map(|c| s + c + 1))
        .unwrap_or(0);
    let end = svg.rfind("</svg>").unwrap_or(svg.len());
    &svg[start..end]
}

fn frame_cache_key(svg: &str, width: u32, height: u32) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    svg.hash(&mut hasher);
    width.hash(&mut hasher);
    height.hash(&mut hasher);
    hasher.finish()
}

/// A slide's SVG drawn as a JPEG for a `width`×`height` screen, fitted and centred on black.
/// A Raspberry Pi takes seconds to draw a photo with resvg, but only a moment to decode this.
/// Cached by `(svg_hash, width, height)` so repeated requests reply in <1 ms.
pub(crate) fn render_frame(svg: &str, width: u32, height: u32) -> Result<Vec<u8>, String> {
    // Up to a 4K screen.
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > 3840 * 2160 {
        return Err(format!("a {width}x{height} frame is not supported"));
    }
    static FRAME_CACHE: OnceLock<Mutex<HashMap<u64, Vec<u8>>>> = OnceLock::new();
    let key = frame_cache_key(svg, width, height);
    if let Some(cached) = FRAME_CACHE
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .ok()
        .and_then(|map| map.get(&key).cloned())
    {
        return Ok(cached);
    }

    let jpeg = draw_jpeg(svg, width, height)?;
    if let Ok(mut map) = FRAME_CACHE
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
    {
        if map.len() >= 32 {
            map.clear();
        }
        map.insert(key, jpeg.clone());
    }
    Ok(jpeg)
}

/// An SVG drawn as a JPEG at any size, fitted and centred on black, and not cached.
pub(crate) fn draw_jpeg(svg: &str, width: u32, height: u32) -> Result<Vec<u8>, String> {
    let tree = usvg::Tree::from_data(svg.as_bytes(), &usvg::Options::default())
        .map_err(|e| format!("the slide's SVG doesn't parse: {e}"))?;
    let size = tree.size();
    let scale = (width as f32 / size.width()).min(height as f32 / size.height());
    let offset_x = ((width as f32 - size.width() * scale) / 2.0).round();
    let offset_y = ((height as f32 - size.height() * scale) / 2.0).round();
    let mut pixmap =
        resvg::tiny_skia::Pixmap::new(width, height).ok_or("the frame can't be allocated")?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale).post_translate(offset_x, offset_y),
        &mut pixmap.as_mut(),
    );
    // Premultiplied over a black background, so the colour channels are the output as they are.
    let rgb: Vec<u8> = pixmap
        .data()
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect();
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, MEDIA_JPEG_QUALITY)
        .encode(&rgb, width, height, image::ExtendedColorType::Rgb8)
        .map_err(|e| format!("the frame can't be encoded: {e}"))?;
    Ok(jpeg)
}

fn svg_pixel_size(width: i64, height: i64) -> (u32, u32) {
    let max_side = 1280.0;
    let w = width.max(1) as f64;
    let h = height.max(1) as f64;
    if w >= h {
        let pixel_width = max_side;
        let pixel_height = (max_side * h / w).round().max(1.0);
        (pixel_width as u32, pixel_height as u32)
    } else {
        let pixel_height = max_side;
        let pixel_width = (max_side * w / h).round().max(1.0);
        (pixel_width as u32, pixel_height as u32)
    }
}

fn render_rect(svg: &mut String, rect: &Rect, fill: &str, sx: f64, sy: f64) {
    if rect.w <= 0 || rect.h <= 0 {
        return;
    }
    svg.push_str(&format!(
        "<rect x=\"{:.3}\" y=\"{:.3}\" width=\"{:.3}\" height=\"{:.3}\" fill=\"#{}\"/>\n",
        rect.x as f64 * sx,
        rect.y as f64 * sy,
        rect.w as f64 * sx,
        rect.h as f64 * sy,
        escape_attr(fill)
    ));
}

fn render_image(svg: &mut String, image: &ImageBox, sx: f64, sy: f64) {
    if image.rect.w <= 0 || image.rect.h <= 0 {
        return;
    }
    svg.push_str(&format!(
        "<image x=\"{:.3}\" y=\"{:.3}\" width=\"{:.3}\" height=\"{:.3}\" href=\"{}\" xlink:href=\"{}\" preserveAspectRatio=\"none\"/>\n",
        image.rect.x as f64 * sx,
        image.rect.y as f64 * sy,
        image.rect.w as f64 * sx,
        image.rect.h as f64 * sy,
        image.href,
        image.href
    ));
}

fn render_text_box(svg: &mut String, text: &TextBox, sx: f64, sy: f64) {
    if text.rect.w <= 0 || text.rect.h <= 0 || text.lines.is_empty() {
        return;
    }
    if let Some(fill) = &text.fill {
        render_rect(svg, &text.rect, fill, sx, sy);
    }

    let rect_x = text.rect.x as f64 * sx;
    let rect_y = text.rect.y as f64 * sy;
    let rect_w = text.rect.w as f64 * sx;
    let rect_h = text.rect.h as f64 * sy;
    let lines = wrap_text_lines(&text.lines, rect_w * 0.98, sy);
    let mut line_heights = lines
        .iter()
        .map(|line| {
            line.runs
                .iter()
                .map(|run| run.style.size_pt * EMU_PER_PT * sy * 1.18)
                .fold(28.0 * EMU_PER_PT * sy * 1.18, f64::max)
        })
        .collect::<Vec<_>>();
    let total_h: f64 = line_heights.iter().sum();
    let max_line_w = lines
        .iter()
        .map(|line| estimate_line_width(line, sy, 1.0))
        .fold(0.0, f64::max);
    let available_h = if lines.len() > text.lines.len() {
        rect_h * 0.82
    } else {
        rect_h
    };
    let fit_scale = [
        if total_h > available_h && total_h > 0.0 {
            (available_h / total_h) * 0.96
        } else {
            1.0
        },
        if max_line_w > rect_w && max_line_w > 0.0 {
            (rect_w / max_line_w) * 0.98
        } else {
            1.0
        },
    ]
    .into_iter()
    .fold(1.0, f64::min)
    .clamp(0.45, 1.0);
    for line_h in &mut line_heights {
        *line_h *= fit_scale;
    }
    let total_h: f64 = line_heights.iter().sum();
    let mut y = match text.body_anchor {
        BodyAnchor::Top => rect_y + line_heights.first().copied().unwrap_or(0.0),
        BodyAnchor::Center => {
            rect_y + (rect_h - total_h) / 2.0 + line_heights.first().copied().unwrap_or(0.0)
        }
        BodyAnchor::Bottom => {
            rect_y + rect_h - total_h + line_heights.first().copied().unwrap_or(0.0)
        }
    };

    for (line, line_h) in lines.iter().zip(line_heights) {
        let (x, anchor) = match line.align {
            Align::Left | Align::Justify => (rect_x, "start"),
            Align::Center => (rect_x + rect_w / 2.0, "middle"),
            Align::Right => (rect_x + rect_w, "end"),
        };
        svg.push_str(&format!(
            "<text x=\"{:.3}\" y=\"{:.3}\" text-anchor=\"{}\" dominant-baseline=\"alphabetic\">",
            x, y, anchor
        ));
        for run in &line.runs {
            let size = run.style.size_pt * EMU_PER_PT * sy * fit_scale;
            let weight = if run.style.bold { "700" } else { "400" };
            let style = if run.style.italic { "italic" } else { "normal" };
            svg.push_str(&format!(
                "<tspan font-family=\"{}\" font-size=\"{:.3}\" font-weight=\"{}\" font-style=\"{}\" fill=\"#{}\">{}</tspan>",
                escape_attr(&run.style.font_family),
                size,
                weight,
                style,
                escape_attr(&run.style.fill),
                escape_text(&run.text)
            ));
        }
        svg.push_str("</text>\n");
        y += line_h;
    }
}

fn wrap_text_lines(lines: &[TextLine], max_width: f64, sy: f64) -> Vec<TextLine> {
    let mut wrapped = Vec::new();
    for line in lines {
        let mut current = TextLine {
            align: line.align,
            runs: Vec::new(),
        };
        let mut current_w = 0.0;

        for run in &line.runs {
            for segment in text_segments(&run.text) {
                let segment = if current.runs.is_empty() {
                    segment.trim_start().to_string()
                } else {
                    segment
                };
                if segment.is_empty() {
                    continue;
                }

                let mut segment_run = run.clone();
                segment_run.text = segment;
                let segment_w = estimate_run_width(&segment_run, sy, 1.0);
                if current_w > 0.0 && current_w + segment_w > max_width {
                    trim_line_end(&mut current);
                    if !current.runs.is_empty() {
                        wrapped.push(current);
                    }
                    current = TextLine {
                        align: line.align,
                        runs: Vec::new(),
                    };
                    current_w = 0.0;
                    segment_run.text = segment_run.text.trim_start().to_string();
                }

                current_w += estimate_run_width(&segment_run, sy, 1.0);
                current.runs.push(segment_run);
            }
        }

        trim_line_end(&mut current);
        if !current.runs.is_empty() {
            wrapped.push(current);
        }
    }

    if wrapped.is_empty() {
        lines.to_vec()
    } else {
        wrapped
    }
}

fn text_segments(text: &str) -> Vec<String> {
    let mut segments = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        current.push(ch);
        if ch.is_whitespace() {
            segments.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        segments.push(current);
    }
    segments
}

fn trim_line_end(line: &mut TextLine) {
    while let Some(last) = line.runs.last_mut() {
        let trimmed = last.text.trim_end().to_string();
        if trimmed.is_empty() {
            line.runs.pop();
        } else {
            last.text = trimmed;
            break;
        }
    }
}

fn estimate_line_width(line: &TextLine, sy: f64, scale: f64) -> f64 {
    line.runs
        .iter()
        .map(|run| estimate_run_width(run, sy, scale))
        .sum()
}

fn estimate_run_width(run: &TextRun, sy: f64, scale: f64) -> f64 {
    let size = run.style.size_pt * EMU_PER_PT * sy * scale;
    let bold_extra = if run.style.bold { 0.03 } else { 0.0 };
    run.text
        .chars()
        .map(|ch| char_width_factor(ch) + bold_extra)
        .sum::<f64>()
        * size
}

fn char_width_factor(ch: char) -> f64 {
    if ch.is_whitespace() {
        0.32
    } else if matches!(
        ch,
        'i' | 'l' | 'I' | '!' | '|' | ':' | ';' | '.' | ',' | '\''
    ) {
        0.30
    } else if matches!(ch, 'm' | 'w' | 'M' | 'W') {
        0.82
    } else if ch.is_uppercase() {
        0.66
    } else {
        0.55
    }
}

fn local_name(name: &[u8]) -> &[u8] {
    name.iter()
        .position(|b| *b == b':')
        .map(|idx| &name[idx + 1..])
        .unwrap_or(name)
}

fn attr_value(e: &BytesStart<'_>, name: &[u8]) -> Option<String> {
    for attr in e.attributes().flatten() {
        if local_name(attr.key.into_inner()) == name {
            return Some(String::from_utf8_lossy(attr.value.as_ref()).to_string());
        }
    }
    None
}

fn attr_i64(e: &BytesStart<'_>, name: &[u8]) -> Option<i64> {
    attr_value(e, name).and_then(|v| v.parse::<i64>().ok())
}

fn escape_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn escape_attr(value: &str) -> String {
    escape_text(value)
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn resolve_zip_path(base_dir: &str, target: &str) -> String {
    let mut parts = PathBuf::from(base_dir);
    parts.push(target);
    let mut normalized = PathBuf::new();
    for component in parts.components() {
        match component {
            Component::ParentDir => {
                normalized.pop();
            }
            Component::Normal(part) => normalized.push(part),
            _ => {}
        }
    }
    normalized.to_string_lossy().replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_without_a_size_inherits_from_its_placeholder() {
        let master = br#"<p:sldMaster xmlns:a="a" xmlns:p="p"><p:txStyles><p:titleStyle><a:lvl1pPr><a:defRPr sz="4400"/></a:lvl1pPr></p:titleStyle><p:bodyStyle><a:lvl1pPr><a:defRPr sz="3200"><a:latin typeface="x"/></a:defRPr></a:lvl1pPr></p:bodyStyle></p:txStyles></p:sldMaster>"#;
        let theme = Theme {
            placeholder_sizes: parse_master_sizes(master).unwrap(),
            ..Theme::default()
        };
        let shape = |ph: &str, body: &str| {
            format!(
                r#"<p:sp><p:nvSpPr><p:nvPr>{ph}</p:nvPr></p:nvSpPr><p:txBody><a:bodyPr>{body}</a:bodyPr><a:p><a:r><a:rPr b="1"/><a:t>Text</a:t></a:r></a:p></p:txBody></p:sp>"#
            )
        };
        let size = |xml: String| {
            let slide =
                format!(r#"<p:sld xmlns:a="a" xmlns:p="p"><p:spTree>{xml}</p:spTree></p:sld>"#);
            let debug = format!(
                "{:?}",
                parse_slide(slide.as_bytes(), &HashMap::new(), &theme, None).unwrap()
            );
            debug
                .split("size_pt: ")
                .nth(1)
                .unwrap()
                .split(',')
                .next()
                .unwrap()
                .to_string()
        };

        assert_eq!(size(shape(r#"<p:ph type="title"/>"#, "")), "44.0");
        assert_eq!(size(shape(r#"<p:ph idx="1"/>"#, "")), "32.0");
        assert_eq!(
            size(shape(
                r#"<p:ph idx="1"/>"#,
                r#"<a:normAutofit fontScale="50000"/>"#
            )),
            "16.0"
        );
        // Not a placeholder: the renderer's own default, as before.
        assert_eq!(size(shape("", "")), "28.0");
    }

    #[test]
    fn a_text_shadow_does_not_colour_the_text() {
        let slide = br#"<p:sld xmlns:a="a" xmlns:p="p"><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:rPr><a:ln><a:solidFill><a:srgbClr val="00FF00"/></a:solidFill></a:ln><a:solidFill><a:schemeClr val="bg1"/></a:solidFill><a:effectLst><a:outerShdw><a:srgbClr val="000000"><a:alpha val="43137"/></a:srgbClr></a:outerShdw></a:effectLst></a:rPr><a:t>Text</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#;

        let items = parse_slide(slide, &HashMap::new(), &Theme::default(), None).unwrap();

        let debug = format!("{items:?}");
        assert!(debug.contains(r#"fill: "FFFFFF""#), "{debug}");
        assert!(
            !debug.contains("000000") && !debug.contains("00FF00"),
            "{debug}"
        );
    }

    #[test]
    fn a_slide_can_have_its_own_background() {
        let slide = br#"<p:sld xmlns:a="a" xmlns:p="p"><p:cSld><p:bg><p:bgPr><a:solidFill><a:schemeClr val="tx1"/></a:solidFill></p:bgPr></p:bg><p:spTree/></p:cSld></p:sld>"#;
        let plain = br#"<p:sld xmlns:p="p"><p:cSld><p:spTree/></p:cSld></p:sld>"#;
        let theme = Theme::default();

        assert_eq!(
            parse_background(slide, &theme).unwrap().as_deref(),
            Some("000000")
        );
        assert_eq!(parse_background(plain, &theme).unwrap(), None);
    }

    #[test]
    fn a_frame_fits_the_slide_to_the_screen_on_black() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="30"><rect width="40" height="30" fill="#f00"/></svg>"##;
        let jpeg = render_frame(svg, 64, 36).expect("frame renders");
        let frame = image::load_from_memory(&jpeg)
            .expect("frame is a JPEG")
            .to_rgb8();
        assert_eq!(frame.dimensions(), (64, 36));
        // 4:3 on 16:9: red in the middle, black bars left and right.
        let [r, g, b] = frame.get_pixel(32, 18).0;
        assert!(r > 200 && g < 60 && b < 60, "middle is {r},{g},{b}");
        let [r, g, b] = frame.get_pixel(2, 18).0;
        assert!(r < 40 && g < 40 && b < 40, "bar is {r},{g},{b}");
        assert!(render_frame(svg, 7680, 4320).is_err());
    }

    #[test]
    fn empty_text_placeholder_end_paragraph_fill_does_not_render_shape() {
        let slide = br#"
            <p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"
                   xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
              <p:cSld>
                <p:spTree>
                  <p:sp>
                    <p:nvSpPr>
                      <p:cNvPr id="2" name="Cim 1"/>
                      <p:cNvSpPr/>
                      <p:nvPr><p:ph type="title"/></p:nvPr>
                    </p:nvSpPr>
                    <p:spPr>
                      <a:xfrm>
                        <a:off x="0" y="0"/>
                        <a:ext cx="8929718" cy="3933056"/>
                      </a:xfrm>
                    </p:spPr>
                    <p:txBody>
                      <a:bodyPr anchor="t"/>
                      <a:lstStyle/>
                      <a:p>
                        <a:pPr algn="l"/>
                        <a:endParaRPr lang="hu-HU" b="1">
                          <a:solidFill><a:schemeClr val="bg1"/></a:solidFill>
                        </a:endParaRPr>
                      </a:p>
                    </p:txBody>
                  </p:sp>
                </p:spTree>
              </p:cSld>
            </p:sld>
        "#;

        let items = parse_slide(slide, &HashMap::new(), &Theme::default(), None).unwrap();

        assert!(items.is_empty(), "{items:#?}");
    }

    /// A photo-like picture: smooth colour with grain, which PNG cannot compress well.
    fn photo(width: u32, height: u32, alpha: u8) -> image::RgbaImage {
        let mut seed = 0x2545_f491_u32;
        image::RgbaImage::from_fn(width, height, |x, y| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let grain = (seed % 24) as u8;
            image::Rgba([
                ((x * 255 / width) as u8).saturating_add(grain),
                ((y * 255 / height) as u8).saturating_add(grain),
                (((x + y) * 127 / (width + height)) as u8).saturating_add(grain),
                alpha,
            ])
        })
    }

    fn png_bytes(image: &image::RgbaImage) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        image.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn large_opaque_picture_is_scaled_to_the_slide_and_stored_as_jpeg() {
        let original = png_bytes(&photo(2400, 1800, u8::MAX));

        let (mime, bytes) = shrink_media(
            "ppt/media/image1.png",
            "image/png",
            original.clone(),
            1280,
            720,
        );

        assert_eq!(mime, "image/jpeg");
        assert!(
            bytes.len() < original.len() / 4,
            "{} -> {}",
            original.len(),
            bytes.len()
        );
        let shrunk = image::load_from_memory(&bytes).unwrap();
        assert_eq!((shrunk.width(), shrunk.height()), (960, 720));
    }

    #[test]
    fn transparent_picture_stays_png() {
        let original = png_bytes(&photo(2400, 1800, 128));

        let (mime, bytes) = shrink_media(
            "ppt/media/image1.png",
            "image/png",
            original.clone(),
            1280,
            720,
        );

        assert_eq!(mime, "image/png");
        let shrunk = image::load_from_memory(&bytes).unwrap();
        assert_eq!((shrunk.width(), shrunk.height()), (960, 720));
        assert!(shrunk.color().has_alpha());
    }

    #[test]
    fn small_or_undecodable_pictures_are_kept() {
        let small = png_bytes(&photo(40, 30, u8::MAX));
        assert_eq!(
            shrink_media("ppt/media/a.png", "image/png", small.clone(), 1280, 720),
            ("image/png", small)
        );

        let garbage = vec![7_u8; KEEP_MEDIA_BYTES + 1];
        assert_eq!(
            shrink_media("ppt/media/b.png", "image/png", garbage.clone(), 1280, 720),
            ("image/png", garbage)
        );
    }

    #[test]
    fn slides_come_in_presentation_order_not_file_order() {
        use std::io::Write as _;

        let path =
            std::env::temp_dir().join(format!("metocast-slide-order-{}.pptx", std::process::id()));
        let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        for (name, xml) in [
            (
                "ppt/presentation.xml",
                r#"<p:presentation><p:sldIdLst><p:sldId id="256" r:id="rId9"/><p:sldId id="257" r:id="rId1"/></p:sldIdLst></p:presentation>"#,
            ),
            (
                "ppt/_rels/presentation.xml.rels",
                r#"<Relationships><Relationship Id="rId1" Target="slides/slide1.xml"/><Relationship Id="rId9" Target="/ppt/slides/slide2.xml"/></Relationships>"#,
            ),
            ("ppt/slides/slide1.xml", "<p:sld/>"),
            ("ppt/slides/slide2.xml", "<p:sld/>"),
        ] {
            zip.start_file(name, options).unwrap();
            zip.write_all(xml.as_bytes()).unwrap();
        }
        zip.finish().unwrap();

        let mut archive = ZipArchive::new(fs::File::open(&path).unwrap()).unwrap();
        let names = slide_entry_names(&mut archive, &path).unwrap();
        metocast_core::best_effort::remove_file_if_present(&path);
        assert_eq!(names, ["ppt/slides/slide2.xml", "ppt/slides/slide1.xml"]);
    }

    /// The deck that motivated shrinking: one big photo shown on four slides.
    #[test]
    fn deck_with_one_photo_on_several_slides_stays_small() {
        use std::io::Write as _;

        let photo_png = png_bytes(&photo(3000, 2000, u8::MAX));
        assert!(
            photo_png.len() > 2 << 20,
            "fixture photo is {} bytes",
            photo_png.len()
        );

        let dir = std::env::temp_dir().join(format!("metocast-svg-media-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("photo-deck.pptx");
        let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("ppt/presentation.xml", options).unwrap();
        zip.write_all(
            br#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:sldSz cx="12192000" cy="6858000"/></p:presentation>"#,
        )
        .unwrap();
        zip.start_file("ppt/media/image1.png", options).unwrap();
        zip.write_all(&photo_png).unwrap();
        for n in 1..=4 {
            zip.start_file(format!("ppt/slides/slide{n}.xml"), options)
                .unwrap();
            zip.write_all(
                br#"<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:cSld><p:spTree><p:pic><p:blipFill><a:blip r:embed="rId2"/></p:blipFill><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="12192000" cy="6858000"/></a:xfrm></p:spPr></p:pic></p:spTree></p:cSld></p:sld>"#,
            )
            .unwrap();
            zip.start_file(format!("ppt/slides/_rels/slide{n}.xml.rels"), options)
                .unwrap();
            zip.write_all(
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/image1.png"/></Relationships>"#,
            )
            .unwrap();
        }
        zip.finish().unwrap();

        let deck = convert_pptx_to_inline_svg(&path).unwrap();
        metocast_core::best_effort::remove_dir_all_if_present(&dir);

        assert_eq!(deck.slides.len(), 4);
        let total: usize = deck.slides.iter().map(|slide| slide.svg.len()).sum();
        for slide in &deck.slides {
            assert!(
                slide.svg.contains("data:image/jpeg;base64,"),
                "slide {}",
                slide.index
            );
        }
        assert!(
            total < 2 << 20,
            "4 slides of a {} byte photo came to {total} bytes",
            photo_png.len()
        );
    }

    #[test]
    fn slides_follow_the_decks_order_not_their_part_numbers() {
        use std::io::Write as _;

        let dir = std::env::temp_dir().join(format!("metocast-slide-order-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("moved.pptx");
        let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        let mut add = |name: &str, xml: &str| {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(xml.as_bytes()).unwrap();
        };
        // The closing slide is stored first, one target is absolute, and a section repeats an id.
        add(
            "ppt/presentation.xml",
            r#"<p:presentation xmlns:p="p" xmlns:r="r"><p:sldIdLst><p:sldId id="314" r:id="rId14"/><p:sldId id="315" r:id="rId15"/><p:sldId id="308" r:id="rId7"/></p:sldIdLst><p:extLst><p14:sldId id="308"/></p:extLst></p:presentation>"#,
        );
        add(
            "ppt/_rels/presentation.xml.rels",
            r#"<Relationships><Relationship Id="rId7" Target="slides/slide6.xml"/><Relationship Id="rId14" Target="slides/slide7.xml"/><Relationship Id="rId15" Target="/ppt/slides/slide10.xml"/></Relationships>"#,
        );
        for (number, text) in [(6, "last"), (7, "first"), (10, "second")] {
            add(
                &format!("ppt/slides/slide{number}.xml"),
                &format!(
                    r#"<p:sld xmlns:a="a" xmlns:p="p"><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>{text}</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#
                ),
            );
        }
        zip.finish().unwrap();

        let mut archive = ZipArchive::new(fs::File::open(&path).unwrap()).unwrap();
        let names = slide_entry_names(&mut archive, &path).unwrap();
        let text_deck = crate::server::presenter::parse_pptx(path.to_str().unwrap()).unwrap();
        metocast_core::best_effort::remove_dir_all_if_present(&dir);

        assert_eq!(
            names,
            [
                "ppt/slides/slide7.xml",
                "ppt/slides/slide10.xml",
                "ppt/slides/slide6.xml"
            ]
        );
        let texts: Vec<&str> = text_deck
            .slides
            .iter()
            .map(|slide| slide.paragraphs[0].lines[0].as_str())
            .collect();
        assert_eq!(texts, ["first", "second", "last"]);
    }

    #[test]
    fn a_damaged_slide_list_still_opens_the_deck() {
        use std::io::Write as _;

        let list = r#"<p:presentation><p:sldIdLst><p:sldId id="1" r:id="b"/><p:sldId id="2" r:id="gone"/><p:sldId id="3" r:id="c"/><p:sldId id="4" r:id="a"/></p:sldIdLst></p:presentation>"#;
        let rels = r#"<Relationships><Relationship Id="a" Target="slides/slide1.xml"/><Relationship Id="b" Target="slides/Slide2.xml"/><Relationship Id="c" Target="slides/slide9.xml"/></Relationships>"#;
        let broken = "<p:presentation><p:sldIdLst></p:presentation>";
        let by_number = ["ppt/slides/slide1.xml", "ppt/slides/slide2.xml"];
        let listed = ["ppt/slides/slide2.xml", "ppt/slides/slide1.xml"];
        let path =
            std::env::temp_dir().join(format!("metocast-damaged-list-{}.pptx", std::process::id()));
        for (case, presentation, rels, expected) in [
            ("missing slides, other letter case", list, rels, listed),
            ("broken list", broken, rels, by_number),
            (
                "broken relationships",
                list,
                "<Relationships></p>",
                by_number,
            ),
        ] {
            let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
            for (name, xml) in [
                ("ppt/presentation.xml", presentation),
                ("ppt/_rels/presentation.xml.rels", rels),
                ("ppt/slides/slide1.xml", "<p:sld/>"),
                ("ppt/slides/slide2.xml", "<p:sld/>"),
            ] {
                zip.start_file(name, zip::write::SimpleFileOptions::default())
                    .unwrap();
                zip.write_all(xml.as_bytes()).unwrap();
            }
            zip.finish().unwrap();

            let mut archive = ZipArchive::new(fs::File::open(&path).unwrap()).unwrap();
            let names = slide_entry_names(&mut archive, &path).unwrap();
            let svg_slides = convert_pptx_to_inline_svg(&path).unwrap().slides.len();
            metocast_core::best_effort::remove_file_if_present(&path);
            assert_eq!(names, expected, "{case}");
            assert_eq!(svg_slides, 2, "{case}");
        }
    }
}
