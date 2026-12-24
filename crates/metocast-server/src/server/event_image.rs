//! The event's image: the logo, title, preacher, readings and date, on a panel beside the month's
//! photo or as plain large type, each dark or light. Drawn on demand from the event, so every app
//! shows the same picture and it is never out of date, and sent to YouTube as the broadcast's
//! thumbnail.

use std::time::Duration;

use axum::{
    Json,
    extract::{Path, Query, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use base64::Engine;
use chrono::{Datelike, Local};
use serde::Deserialize;
use sha2::Digest;
use sqlx::PgPool;
use uuid::Uuid;

pub use metocast_core::events::{EventImage, EventImageSettings, ImageStyle};

use crate::connectors::youtube;
use crate::database::settings;
use crate::models::event::{Event, fetch_event};
use crate::server::{AppState, presenter::presenter_svg, welcome};

const SETTINGS_KEY: &str = "event_image";
/// YouTube's recommended thumbnail size; it takes at most 2 MB.
const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;
/// 8K.
const LARGEST: u32 = 7680;
/// For drawing and sending a thumbnail, downloads included: broadcasts are scheduled one by one, so
/// a stalled connection here would hold up the others.
const SEND_TIMEOUT: Duration = Duration::from_secs(60);
const PHOTO_WIDTH: u32 = 420;
const LEFT: f64 = 64.0;
/// The width text may take on the panel, and across the plain image.
const PANEL_TEXT: f64 = 748.0;
const PLAIN_TEXT: f64 = 1152.0;
const TOP: f64 = 56.0;
const BOTTOM: f64 = 52.0;
const LOGO_HEIGHT: f64 = 104.0;
const RED: &str = "#ea0029";
const SMALLEST_TITLE: f64 = 44.0;
const TITLE_LEADING: f64 = 1.08;

/// The width of `value` at a font size of 1, measured with the font it is drawn in.
fn width(value: &str, weight: u32) -> f64 {
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"9000\" height=\"200\"><text y=\"100\" font-family=\"Montserrat, sans-serif\" font-size=\"100\" font-weight=\"{weight}\">{}</text></svg>",
        welcome::escape(value)
    );
    usvg::Tree::from_data(svg.as_bytes(), welcome::text_options()).map_or(0.0, |tree| {
        f64::from(tree.root().abs_bounding_box().right()) / 100.0
    })
}

/// `value`, cut with "…" when it is wider than `limit` (at a font size of 1).
fn cut(value: &str, weight: u32, limit: f64) -> String {
    if width(value, weight) <= limit {
        return value.to_string();
    }
    let mut kept: Vec<char> = value.chars().collect();
    while kept.pop().is_some() {
        let shorter = format!("{}…", kept.iter().collect::<String>().trim_end());
        if width(&shorter, weight) <= limit {
            return shorter;
        }
    }
    String::new()
}

/// Breaks the words, each with its width, into lines no wider than `limit`; a word that is wider
/// by itself gets its own line.
fn wrap(words: &[(&str, f64)], space: f64, limit: f64) -> Vec<String> {
    let mut lines: Vec<(String, f64)> = Vec::new();
    for (word, word_width) in words {
        match lines.last_mut() {
            Some((line, used)) if *used + space + word_width <= limit => {
                line.push(' ');
                line.push_str(word);
                *used += space + word_width;
            }
            _ => lines.push(((*word).to_string(), *word_width)),
        }
    }
    lines.into_iter().map(|(line, _)| line).collect()
}

/// The title's font size, `largest` at most, and lines: the largest that fits `room` pixels of
/// height and `across` of width without breaking a word. A title too long even at the smallest
/// size is cut with "…".
fn fit_title(title: &str, largest: f64, across: f64, room: f64) -> (f64, Vec<String>) {
    let words: Vec<(&str, f64)> = title
        .split_whitespace()
        .map(|word| (word, width(word, 700)))
        .collect();
    let space = width("a a", 700) - 2.0 * width("a", 700);
    let widest = words.iter().map(|(_, w)| *w).fold(0.0, f64::max);
    let mut size = largest;
    loop {
        let limit = across / size;
        let mut lines = wrap(&words, space, limit);
        if widest <= limit && lines.len() as f64 * size * TITLE_LEADING <= room {
            return (size, lines);
        }
        if size <= SMALLEST_TITLE {
            let most = ((room / (size * TITLE_LEADING)) as usize).max(1);
            if lines.len() > most {
                let rest = lines.split_off(most - 1).join(" ");
                lines.push(rest);
            }
            let lines = lines.iter().map(|line| cut(line, 700, limit)).collect();
            return (size, lines);
        }
        size = (size - 4.0).max(SMALLEST_TITLE);
    }
}

/// `value` with the size it is set at: `size`, or smaller to fit `across`, down to `smallest`,
/// where it is cut.
fn fit_line(value: &str, weight: u32, across: f64, size: f64, smallest: f64) -> (f64, String) {
    let size = (across / width(value, weight).max(0.01)).clamp(smallest, size);
    (size, cut(value, weight, across / size))
}

fn text(svg: &mut String, value: &str, (x, y): (f64, f64), size: f64, weight: u32, fill: &str) {
    svg.push_str(&format!(
        "<text x=\"{x:.1}\" y=\"{y:.1}\" font-family=\"Montserrat, sans-serif\" font-size=\"{size:.1}\" font-weight=\"{weight}\" fill=\"{fill}\">{}</text>\n",
        welcome::escape(value)
    ));
}

fn is_panel(style: ImageStyle) -> bool {
    !matches!(style, ImageStyle::PlainLight | ImageStyle::PlainDark)
}

fn is_light(style: ImageStyle) -> bool {
    matches!(style, ImageStyle::PanelLight | ImageStyle::PlainLight)
}

/// The background, text and quieter text colours.
fn colours(style: ImageStyle) -> [&'static str; 3] {
    if is_light(style) {
        ["#ffffff", "#16181d", "#4d525d"]
    } else {
        ["#16181d", "#ffffff", "#c9ccd3"]
    }
}

/// The panel's text and red rule. Set from the bottom up, so what an event lacks leaves its room
/// to the title.
fn panel(event: &EventImage, readings: &str, date: &str) -> String {
    let [_, ink, quiet] = colours(event.style);
    let mut layer = String::new();
    let mut y = f64::from(HEIGHT) - BOTTOM - 8.0;
    for (value, size, smallest, weight, fill, leading) in [
        (date, 26.0, 26.0, 500, quiet, 42.0),
        (readings, 30.0, 22.0, 600, ink, 48.0),
        (event.speaker.trim(), 40.0, 28.0, 700, ink, 50.0),
    ] {
        if value.is_empty() {
            continue;
        }
        let (size, value) = fit_line(value, weight, PANEL_TEXT, size, smallest);
        text(&mut layer, &value, (LEFT, y), size, weight, fill);
        y -= leading;
    }
    let rule = y - 12.0;
    layer.push_str(&format!(
        "<rect x=\"{LEFT}\" y=\"{rule:.1}\" width=\"96\" height=\"10\" fill=\"{RED}\"/>\n"
    ));
    let room = rule - 28.0 - (TOP + LOGO_HEIGHT + 28.0);
    let (size, lines) = fit_title(&event.title, 128.0, PANEL_TEXT, room);
    // The descenders of the last line end just above the rule.
    let mut y = rule - 28.0 - size * 0.2;
    for line in lines.iter().rev() {
        text(&mut layer, line, (LEFT, y), size, 700, ink);
        y -= size * TITLE_LEADING;
    }
    layer
}

/// The plain image's text: the title from the top, the preacher and readings under it, and the
/// date beside the logo, which ends at `logo_right`.
fn plain(event: &EventImage, readings: &str, date: &str, logo_right: f64) -> String {
    let [_, ink, quiet] = colours(event.style);
    let mut layer = String::new();
    let logo_top = f64::from(HEIGHT) - BOTTOM - LOGO_HEIGHT;
    text(
        &mut layer,
        date,
        (logo_right + 40.0, logo_top + LOGO_HEIGHT * 0.6),
        30.0,
        500,
        quiet,
    );
    let speaker = event.speaker.trim().to_uppercase();
    let readings = readings.to_uppercase();
    let both = !speaker.is_empty() && !readings.is_empty();
    // One line with a red dot between them, or two lines when that would get too small.
    let gap = 60.0;
    let one_line = (PLAIN_TEXT - gap) / (width(&speaker, 700) + width(&readings, 500)).max(0.01);
    let stacked = both && one_line < 26.0;
    let room = logo_top - 40.0 - TOP - if stacked { 110.0 } else { 74.0 };
    let (size, lines) = fit_title(&event.title, 140.0, PLAIN_TEXT, room);
    let mut y = TOP + size * 0.82;
    for line in &lines {
        text(&mut layer, line, (LEFT, y), size, 700, ink);
        y += size * TITLE_LEADING;
    }
    // From the last baseline, clear of its descenders, to the next line's.
    y += 66.0 - size * (TITLE_LEADING - 0.2);
    if both && !stacked {
        let size = one_line.min(38.0);
        text(&mut layer, &speaker, (LEFT, y), size, 700, ink);
        let dot = LEFT + width(&speaker, 700) * size + gap / 2.0;
        layer.push_str(&format!(
            "<circle cx=\"{dot:.1}\" cy=\"{:.1}\" r=\"7\" fill=\"{RED}\"/>\n",
            y - size * 0.35
        ));
        text(&mut layer, &readings, (dot + gap / 2.0, y), size, 500, ink);
        return layer;
    }
    for (value, weight) in [(speaker, 700), (readings, 500)] {
        if value.is_empty() {
            continue;
        }
        let (size, value) = fit_line(&value, weight, PLAIN_TEXT, 38.0, 24.0);
        text(&mut layer, &value, (LEFT, y), size, weight, ink);
        y += 46.0;
    }
    layer
}

/// The image as SVG, its text as outlines.
fn image_svg(
    event: &EventImage,
    date: &str,
    photo: Option<&[u8]>,
    logo: (&str, &[u8]),
) -> Result<String, String> {
    let readings = [&event.textus, &event.leckio]
        .into_iter()
        .map(|reading| reading.trim())
        .filter(|reading| !reading.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    let is_panel = is_panel(event.style);
    let logo_width = (LOGO_HEIGHT * welcome::logo_aspect(logo.0, logo.1)).min(480.0);
    let (logo_top, layer) = if is_panel {
        (TOP, panel(event, &readings, date))
    } else {
        (
            f64::from(HEIGHT) - BOTTOM - LOGO_HEIGHT,
            plain(event, &readings, date, LEFT + logo_width),
        )
    };
    let open = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" viewBox=\"0 0 {WIDTH} {HEIGHT}\" width=\"{WIDTH}\" height=\"{HEIGHT}\">\n"
    );
    let flat = presenter_svg::flatten_text_to_paths(
        &format!("{open}{layer}</svg>"),
        welcome::text_options(),
    );
    let encode = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
    let mut under = format!(
        "<rect width=\"{WIDTH}\" height=\"{HEIGHT}\" fill=\"{}\"/>\n\
         <image x=\"{LEFT}\" y=\"{logo_top}\" width=\"{logo_width:.1}\" height=\"{LOGO_HEIGHT}\" preserveAspectRatio=\"xMinYMid meet\" href=\"data:{};base64,{}\"/>\n",
        colours(event.style)[0],
        logo.0,
        encode(logo.1)
    );
    // At the stored photo's own height, 1080, for sizes above YouTube's.
    if let Some(photo) = photo.filter(|_| is_panel) {
        let cropped = image::load_from_memory(photo)
            .map_err(|e| format!("Couldn't read the photo: {e}"))?
            .resize_to_fill(
                PHOTO_WIDTH * 3 / 2,
                HEIGHT * 3 / 2,
                image::imageops::FilterType::CatmullRom,
            )
            .to_rgb8();
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 92)
            .encode_image(&cropped)
            .map_err(|e| format!("Couldn't encode the photo: {e}"))?;
        under.push_str(&format!(
            "<image x=\"{}\" y=\"0\" width=\"{PHOTO_WIDTH}\" height=\"{HEIGHT}\" href=\"data:image/jpeg;base64,{}\"/>\n",
            WIDTH - PHOTO_WIDTH,
            encode(&jpeg)
        ));
    }
    Ok(welcome::insert_after_svg_open(&flat, &under))
}

/// The image as SVG, and whether it is final: `false` while the photo or the font isn't
/// downloaded yet.
async fn compose(state: &AppState, mut event: EventImage) -> Result<(String, bool), String> {
    let stored: EventImageSettings = settings::get_json(&state.pool, SETTINGS_KEY).await;
    event.style = event.style.or(stored.style);
    let date = event.date_time.with_timezone(&Local).date_naive();
    let art = welcome::artwork(
        &state.pool,
        state.media.tools_dir(),
        date.month() as usize,
        is_light(event.style),
    )
    .await
    .map_err(|e| e.to_string())?;
    let date = welcome::service_date(date, &art.language);
    tokio::task::spawn_blocking(move || {
        let svg = image_svg(
            &event,
            &date,
            art.photo.as_deref(),
            (&art.logo.0, &art.logo.1),
        )?;
        let has_photo = art.photo.is_some() || !is_panel(event.style);
        Ok((svg, has_photo && art.has_font))
    })
    .await
    .map_err(|e| format!("event image render failed: {e}"))?
}

async fn jpeg(svg: String, width: u32) -> Result<Vec<u8>, String> {
    tokio::task::spawn_blocking(move || {
        presenter_svg::draw_jpeg(&svg, width, width * HEIGHT / WIDTH)
    })
    .await
    .map_err(|e| format!("event image render failed: {e}"))?
}

fn image_of(event: &Event) -> EventImage {
    let reading = |kind: &str| {
        event
            .bible_references
            .iter()
            .find(|reference| reference.r#type == kind)
            .map(|reference| reference.reference.clone())
            .unwrap_or_default()
    };
    EventImage {
        title: event.title.clone(),
        speaker: event.speaker.clone(),
        date_time: event.date_time,
        textus: reading("textus"),
        leckio: reading("leckio"),
        style: event.image_style,
    }
}

/// Sends the event's image to YouTube as `broadcast_id`'s thumbnail, unless it is turned off or
/// that broadcast already has this very image. What happened is kept in the YouTube connection's
/// `extra` (`imageHash`, or `imageError` for the apps to show): a refused thumbnail, such as on a
/// channel that isn't verified, leaves the broadcast scheduled.
// ponytail: a failure is tried again at the event's next save, not by a job of its own.
pub async fn send_to_youtube(
    state: &AppState,
    event: &Event,
    broadcast_id: &str,
) -> anyhow::Result<()> {
    let stored: EventImageSettings = settings::get_json(&state.pool, SETTINGS_KEY).await;
    if !stored.send_to_youtube || !event.youtube_image_enabled {
        // Forgotten, so turning it on again sends the image over a thumbnail set in between.
        note(&state.pool, event.id, "imageHash", None).await?;
        return note(&state.pool, event.id, "imageError", None).await;
    }
    let send = async {
        let (svg, is_final) = compose(state, image_of(event))
            .await
            .map_err(anyhow::Error::msg)?;
        anyhow::ensure!(is_final, "event_image_not_ready");
        let jpeg = jpeg(svg, WIDTH).await.map_err(anyhow::Error::msg)?;
        let mut hasher = sha2::Sha256::new();
        hasher.update(broadcast_id);
        hasher.update(&jpeg);
        let hash = hex::encode(hasher.finalize());
        let before = event
            .connection("youtube")
            .and_then(|connection| connection.extra.as_ref())
            .and_then(|extra| extra["imageHash"].as_str());
        if before != Some(hash.as_str()) {
            let token = youtube::load_tokens(&state.pool)
                .await
                .ok_or_else(|| anyhow::anyhow!("not_authenticated"))?
                .access_token;
            youtube::set_thumbnail(&token, broadcast_id, jpeg).await?;
        }
        anyhow::Ok(hash)
    };
    let sent = tokio::time::timeout(SEND_TIMEOUT, send)
        .await
        .unwrap_or_else(|_| Err(anyhow::anyhow!("event_image_timeout")));
    match sent {
        Ok(hash) => {
            note(&state.pool, event.id, "imageHash", Some(&hash)).await?;
            note(&state.pool, event.id, "imageError", None).await
        }
        Err(error) => {
            tracing::warn!(event_id = %event.id, "event image not sent to YouTube: {error:#}");
            note(
                &state.pool,
                event.id,
                "imageError",
                Some(&error.to_string()),
            )
            .await
        }
    }
}

/// Sets `key` in the event's YouTube connection's `extra`, or removes it.
async fn note(pool: &PgPool, event_id: Uuid, key: &str, value: Option<&str>) -> anyhow::Result<()> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET LOCAL app.skip_sync_notify = 'true'")
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "UPDATE event_connections SET extra = CASE WHEN $3::text IS NULL \
             THEN extra - $2 \
             ELSE COALESCE(extra, '{}'::jsonb) || jsonb_build_object($2, $3) END \
         WHERE event_id = $1 AND platform = 'youtube'",
    )
    .bind(event_id)
    .bind(key)
    .bind(value)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Format {
    #[default]
    Jpeg,
    Svg,
}

/// `?format=svg` for the picture as SVG, its text as outlines; `?width=` for a JPEG of another
/// size, up to 8K. The photo is stored at 1920×1080, so it gets no sharper than that.
#[derive(Default, Deserialize)]
pub struct Output {
    #[serde(default)]
    format: Format,
    width: Option<u32>,
}

async fn respond(state: &AppState, event: EventImage, output: Output) -> Response {
    let width = output.width.unwrap_or(WIDTH);
    if !(320..=LARGEST).contains(&width) {
        return welcome::bad_request(format!("The width must be 320 to {LARGEST}"));
    }
    let svg = match compose(state, event).await {
        Ok((svg, _)) => svg,
        Err(e) => return welcome::internal(e),
    };
    if matches!(output.format, Format::Svg) {
        return ([(header::CONTENT_TYPE, "image/svg+xml")], svg).into_response();
    }
    match jpeg(svg, width).await {
        Ok(jpeg) => ([(header::CONTENT_TYPE, "image/jpeg")], jpeg).into_response(),
        Err(e) => welcome::internal(e),
    }
}

/// `POST /api/events/image`: the image for an event that is still being edited.
pub async fn draft_route(
    State(state): State<AppState>,
    Query(output): Query<Output>,
    Json(event): Json<EventImage>,
) -> Response {
    // Far more than fits in the picture; every word of the title is measured.
    if [&event.title, &event.speaker, &event.textus, &event.leckio]
        .iter()
        .any(|value| value.chars().count() > 500)
    {
        return welcome::bad_request("The text is too long for the image".to_string());
    }
    respond(&state, event, output).await
}

/// `GET /api/events/{id}/image`: a saved event's image.
pub async fn saved_route(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Query(output): Query<Output>,
) -> Response {
    match fetch_event(id, &state.pool).await {
        Ok(Some(event)) => respond(&state, image_of(&event), output).await,
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => welcome::internal(e),
    }
}

/// `GET /api/settings/event-image`.
pub async fn get_settings(State(state): State<AppState>) -> impl IntoResponse {
    Json(settings::get_json::<EventImageSettings>(&state.pool, SETTINGS_KEY).await)
}

/// `PUT /api/settings/event-image`.
pub async fn put_settings(
    State(state): State<AppState>,
    Json(body): Json<EventImageSettings>,
) -> Response {
    match settings::set_json(&state.pool, SETTINGS_KEY, &body).await {
        Ok(()) => Json(body).into_response(),
        Err(e) => welcome::internal(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: &str = "Gyülekezeti nap – esti istentisztelet úrvacsorával";

    #[test]
    fn a_short_title_is_large_and_a_long_one_shrinks_without_breaking_words() {
        welcome::tests::use_repo_fonts();
        let (size, lines) = fit_title("Az élet kenyere", 128.0, PANEL_TEXT, 280.0);
        assert_eq!((size, lines.len()), (128.0, 2));
        let (size, lines) = fit_title(LONG, 128.0, PANEL_TEXT, 280.0);
        assert!(size < 128.0 && size > SMALLEST_TITLE, "{size}");
        assert_eq!(lines.join(" "), LONG);
        for line in &lines {
            assert!(width(line, 700) * size <= PANEL_TEXT + 1.0, "{line}");
        }
    }

    #[test]
    fn a_title_that_cannot_fit_is_cut_with_an_ellipsis() {
        welcome::tests::use_repo_fonts();
        for title in ["istentisztelet ".repeat(30), "a".repeat(400)] {
            let (size, lines) = fit_title(&title, 128.0, PANEL_TEXT, 280.0);
            assert_eq!(size, SMALLEST_TITLE);
            assert!(lines.len() as f64 * size * TITLE_LEADING <= 280.0);
            assert!(lines.last().unwrap().ends_with('…'));
            assert!(lines.iter().all(|l| width(l, 700) * size <= PANEL_TEXT));
        }
        assert!(fit_title("  ", 128.0, PANEL_TEXT, 280.0).1.is_empty());
    }

    /// Every style, with a short and a long title: the right size, small enough for YouTube, the
    /// style's own background, and a photo only on the panel. `METOCAST_IMAGE_OUT=<folder>` also
    /// writes the pictures there, to look at.
    #[test]
    fn every_style_is_a_thumbnail_youtube_takes() {
        welcome::tests::use_repo_fonts();
        let dark_logo =
            String::from_utf8_lossy(welcome::DEFAULT_LOGO).replace("fill:#fff", "fill:#16181d");
        for style in [
            ImageStyle::PanelDark,
            ImageStyle::PanelLight,
            ImageStyle::PlainLight,
            ImageStyle::PlainDark,
        ] {
            for (name, title, speaker, month) in [
                ("short", "Az élet kenyere", "Minta Péter", 7),
                ("long", LONG, "", 11),
                ("escaped", "Hit & <remény>", "Minta Péter", 1),
            ] {
                let event = EventImage {
                    title: title.to_string(),
                    speaker: speaker.to_string(),
                    date_time: "2027-07-11T08:00:00Z".parse().unwrap(),
                    textus: "1Korinthus 11,23–26".to_string(),
                    leckio: "Zsoltárok 103,1–13".to_string(),
                    style,
                };
                let logo = if is_light(style) {
                    dark_logo.as_bytes()
                } else {
                    welcome::DEFAULT_LOGO
                };
                let photo = welcome::tests::default_photo(month);
                let date = "2027. július 11. vasárnap";
                let svg = image_svg(&event, date, Some(&photo), ("image/svg+xml", logo)).unwrap();
                assert!(!svg.contains("<text"));
                assert_eq!(svg.contains("image/jpeg"), is_panel(style));
                let jpeg = presenter_svg::draw_jpeg(&svg, WIDTH, HEIGHT).unwrap();
                assert!(jpeg.len() < 2 * 1024 * 1024);
                let picture = image::load_from_memory(&jpeg).unwrap().to_rgb8();
                assert_eq!(picture.dimensions(), (WIDTH, HEIGHT));
                let corner = picture.get_pixel(8, 8).0;
                assert!(corner.iter().all(|c| (*c > 200) == is_light(style)));
                if let Ok(folder) = std::env::var("METOCAST_IMAGE_OUT") {
                    let file = format!("{folder}/{}-{name}.jpg", style.as_str());
                    std::fs::write(file, jpeg).unwrap();
                }
            }
        }
    }
}
