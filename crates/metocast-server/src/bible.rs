//! Bible lookups against the two upstream Hungarian Bible APIs, normalised into
//! one passage shape. Lives in the core so every UI — desktop, browser or remote
//! client — gets the same result without its own CORS workaround.
//!
//! szentiras.eu requires a free API key on every `/api/*` call, sent as an
//! `X-API-Key` header. It is held by the `szentiras` connector config, so the
//! caller passes it in. Reference autocomplete (`/kereses/suggest`) is public.

use serde::{Deserialize, Serialize};

/// Upstream base URLs; overridable for testing or a self-hosted mirror.
fn v2_api_url() -> String {
    std::env::var("METOCAST_BIBLE_V2_URL")
        .unwrap_or_else(|_| "https://api.nyiregyhazimetodista.hu".to_string())
}

fn legacy_api_url() -> String {
    std::env::var("METOCAST_BIBLE_LEGACY_URL")
        .unwrap_or_else(|_| "https://szentiras.eu".to_string())
}

pub use metocast_core::events::{BiblePassage, BibleVerse};

/// OSIS book ids in canonical order, as `/v2/books` lists them: `book_id` 1 is Genesis.
const OSIS_BOOKS: [&str; 66] = [
    "Gen", "Exod", "Lev", "Num", "Deut", "Josh", "Judg", "Ruth", "1Sam", "2Sam", "1Kgs", "2Kgs",
    "1Chr", "2Chr", "Ezra", "Neh", "Esth", "Job", "Ps", "Prov", "Eccl", "Song", "Isa", "Jer",
    "Lam", "Ezek", "Dan", "Hos", "Joel", "Amos", "Obad", "Jonah", "Mic", "Nah", "Hab", "Zeph",
    "Hag", "Zech", "Mal", "Matt", "Mark", "Luke", "John", "Acts", "Rom", "1Cor", "2Cor", "Gal",
    "Eph", "Phil", "Col", "1Thess", "2Thess", "1Tim", "2Tim", "Titus", "Phlm", "Heb", "Jas",
    "1Pet", "2Pet", "1John", "2John", "3John", "Jude", "Rev",
];

// One chapter from `/v2/read/{book}/{chapter}`
#[derive(Debug, Deserialize)]
struct ReadChapter {
    verses: Vec<ReadVerse>,
}

#[derive(Debug, Deserialize)]
struct ReadVerse {
    verse_num: i32,
    text: String,
}

// Reference parser and UF/RUF text (nyiregyhazimetodista.hu/suggest)
#[derive(Debug, Serialize, Deserialize, Clone)]
struct V2Verse {
    pub chapter: i32,
    pub verse: i32,
    pub text: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct V2ParsedRef {
    pub book: String,
    pub book_id: i32,
    pub chapter_from: i32,
    pub chapter_to: Option<i32>,
    pub verse_from: Option<i32>,
    pub verse_to: Option<i32>,
}

#[derive(Debug, Serialize, Deserialize)]
struct V2SuggestResponse {
    pub label: String,
    pub link: String,
    pub hungarian_label: String,
    pub parsed_refs: Vec<V2ParsedRef>,
    pub verses: Vec<V2Verse>,
    pub verses_as_text: Vec<String>,
}

// Legacy API types (szentiras.eu)
#[derive(Debug, Serialize, Deserialize, Clone)]
struct LegacyLocation {
    pub gepi: String,
    pub szep: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct LegacyNote {
    pub position: Option<i32>,
    pub text: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct LegacyVerse {
    pub szoveg: String,
    #[serde(default)]
    pub jegyzetek: Vec<LegacyNote>,
    pub hely: LegacyLocation,
}

#[derive(Debug, Serialize, Deserialize)]
struct LegacyTranslation {
    pub nev: String,
    pub rov: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct LegacyAnswer {
    pub versek: Vec<LegacyVerse>,
    pub forditas: LegacyTranslation,
}

#[derive(Debug, Serialize, Deserialize)]
struct LegacySearchQuery {
    pub feladat: String,
    pub hivatkozas: String,
    pub forma: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct LegacySearchResponse {
    pub keres: LegacySearchQuery,
    pub valasz: LegacyAnswer,
}

// Suggestion from szentiras.eu
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct LegacySuggestion {
    pub cat: String,
    pub label: String,
    pub link: String,
}

fn map_suggestion_label(label: &str) -> String {
    let books = [
        ("Ter", "1Móz"),
        ("Kiv", "2Móz"),
        ("Lev", "3Móz"),
        ("Szám", "4Móz"),
        ("MTörv", "5Móz"),
    ];
    let mut result = label.to_string();
    for (from, to) in books.iter() {
        result = result.replace(from, to);
    }
    result
}

// Remove HTML heading tags from verse text
fn remove_headings(html: &str) -> String {
    let re = regex::Regex::new(r"<h[1-6][^>]*>[\s\S]*?</h[1-6]>")
        .unwrap_or_else(|_| regex::Regex::new("").unwrap());
    re.replace_all(html, "").to_string()
}

// Remove <br> tags from verse text
fn remove_breaks(html: &str) -> String {
    let re =
        regex::Regex::new(r"<br\s*/?>(\s*)?").unwrap_or_else(|_| regex::Regex::new("").unwrap());
    re.replace_all(html, "").to_string()
}

// Clean HTML from verse text
fn clean_verse_text(text: &str) -> String {
    let cleaned = remove_headings(text);
    let cleaned = remove_breaks(&cleaned);
    // Remove any remaining HTML tags
    let re = regex::Regex::new(r"<[^>]*>").unwrap_or_else(|_| regex::Regex::new("").unwrap());
    re.replace_all(&cleaned, "").to_string()
}

/// Fetches a passage from whichever upstream API the translation belongs to.
/// `*_v2` translations use our own API; everything else uses the legacy API.
pub async fn fetch_passage(
    reference: &str,
    translation: &str,
    szentiras_api_key: Option<&str>,
) -> Result<BiblePassage, String> {
    match translation.strip_suffix("_v2") {
        // These two keep the older endpoint: `/v2/read` numbers verses the English way (Joel 2:28,
        // Psalm 51:1), not as the printed UF and RUF do (Jóel 3,1, Zsolt 51,3).
        Some(v2_translation @ ("UF" | "RUF")) => fetch_v2(reference, v2_translation).await,
        Some(v2_translation) => fetch_read(reference, v2_translation).await,
        None => fetch_legacy(reference, translation, szentiras_api_key).await,
    }
}

/// Which upstream a request goes to, so an error names the right one.
#[derive(Clone, Copy)]
enum Upstream {
    /// Our own Bible API, for the `*_v2` translations.
    V2,
    /// szentiras.eu, which needs the connector's API key.
    Szentiras,
}

async fn get_json<T: serde::de::DeserializeOwned>(
    url: &str,
    upstream: Upstream,
    api_key: Option<&str>,
) -> Result<T, String> {
    let mut request = reqwest::Client::new().get(url);
    if let Some(key) = api_key {
        request = request.header("X-API-Key", key);
    }

    let response = request
        .send()
        .await
        .map_err(|e| format!("Request failed: {e}"))?;

    let status = response.status();
    // Cloudflare's bot check answers 403 with this header; no API key is involved.
    if response.headers().contains_key("cf-mitigated") {
        return Err(format!(
            "{} is behind a Cloudflare browser check, which turns away Metocast. Let API requests through in that site's Cloudflare settings.",
            upstream_name(url)
        ));
    }
    if !status.is_success() {
        if let Upstream::V2 = upstream {
            return Err(format!("{} answered {status}.", upstream_name(url)));
        }
        return Err(match status.as_u16() {
            401 => "szentiras.eu rejected the API key. Set a valid key in the Szentírás connector settings (free at https://szentiras.eu/profile/api-keys).".to_string(),
            403 => "The szentiras.eu API key is disabled.".to_string(),
            429 => "szentiras.eu rate limit reached (60 requests/minute by default). Try again shortly.".to_string(),
            _ => format!("API error: {status}"),
        });
    }

    response
        .json()
        .await
        .map_err(|e| format!("Parse error: {e}"))
}

/// "The Bible API at api.example.org", for messages.
fn upstream_name(url: &str) -> String {
    let host = reqwest::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_else(|| url.to_string());
    format!("The Bible API at {host}")
}

/// Parses the reference; the verses it carries are UF or RUF only (any other code gets RUF).
async fn fetch_suggest(reference: &str, translation: &str) -> Result<V2SuggestResponse, String> {
    let url = format!(
        "{}/suggest/{}/{}",
        v2_api_url(),
        urlencoding::encode(reference),
        translation
    );
    get_json(&url, Upstream::V2, None).await
}

async fn fetch_v2(reference: &str, translation: &str) -> Result<BiblePassage, String> {
    let data = fetch_suggest(reference, translation).await?;

    let label = if data.hungarian_label.is_empty() {
        reference.to_string()
    } else {
        data.hungarian_label
    };

    Ok(BiblePassage {
        label,
        verses: data
            .verses
            .into_iter()
            .map(|v| BibleVerse {
                chapter: v.chapter,
                verse: v.verse,
                text: clean_verse_text(&v.text),
            })
            .collect(),
    })
}

/// Whether `parsed` covers this verse.
fn covers(parsed: &V2ParsedRef, chapter: i32, verse: i32) -> bool {
    let last_chapter = parsed.chapter_to.unwrap_or(parsed.chapter_from);
    let first = (parsed.chapter_from, parsed.verse_from.unwrap_or(1));
    let last_verse = match (parsed.verse_to, parsed.verse_from, parsed.chapter_to) {
        (Some(verse), _, _) => verse,
        (None, Some(verse), None) => verse,
        _ => i32::MAX,
    };
    (first..=(last_chapter, last_verse)).contains(&(chapter, verse))
}

/// Reads a passage from `/v2/read`, a chapter at a time. The reference is parsed by the older
/// endpoint, because v2's own reference search turns "Jn 3,16-4,2" into John 3:2.
async fn fetch_read(reference: &str, translation: &str) -> Result<BiblePassage, String> {
    let parsed = fetch_suggest(reference, "RUF").await?;
    let translation = translation.to_lowercase();

    let mut verses = Vec::new();
    for part in &parsed.parsed_refs {
        let book = usize::try_from(part.book_id - 1)
            .ok()
            .and_then(|index| OSIS_BOOKS.get(index))
            .ok_or_else(|| format!("Unknown Bible book in \"{reference}\"."))?;
        // ponytail: one request per chapter in turn; fetch them together if long readings feel slow.
        for chapter in part.chapter_from..=part.chapter_to.unwrap_or(part.chapter_from) {
            let url = format!(
                "{}/v2/read/{book}/{chapter}?translation={}",
                v2_api_url(),
                urlencoding::encode(&translation)
            );
            let data: ReadChapter = get_json(&url, Upstream::V2, None).await?;
            verses.extend(
                data.verses
                    .into_iter()
                    .filter(|v| covers(part, chapter, v.verse_num))
                    .map(|v| BibleVerse {
                        chapter,
                        verse: v.verse_num,
                        text: clean_verse_text(&v.text),
                    }),
            );
        }
    }

    // The parser's label for a range across chapters is garbled: "Jn 3-4:35-2" for "Jn 3,35-4,2".
    let across_chapters = parsed
        .parsed_refs
        .iter()
        .any(|part| part.chapter_to.is_some() && part.verse_from.is_some());

    Ok(BiblePassage {
        label: if parsed.hungarian_label.is_empty() || across_chapters {
            reference.to_string()
        } else {
            parsed.hungarian_label
        },
        verses,
    })
}

async fn fetch_legacy(
    reference: &str,
    translation: &str,
    api_key: Option<&str>,
) -> Result<BiblePassage, String> {
    // Strip the leading slash suggestions carry, and encode only spaces so the
    // commas of Hungarian verse notation survive.
    let clean_ref = reference.trim_start_matches('/').replace(' ', "%20");
    let url = format!(
        "{}/api/idezet/{}/{}",
        legacy_api_url(),
        clean_ref,
        translation
    );
    let data: LegacySearchResponse = get_json(&url, Upstream::Szentiras, api_key).await?;

    Ok(BiblePassage {
        label: data.keres.hivatkozas,
        verses: data
            .valasz
            .versek
            .into_iter()
            .enumerate()
            .map(|(index, v)| {
                let (chapter, verse) = parse_gepi(&v.hely.gepi, index);
                BibleVerse {
                    chapter,
                    verse,
                    text: clean_verse_text(&v.szoveg),
                }
            })
            .collect(),
    })
}

/// szentiras.eu calls this the "machine code". Current responses use the USX book
/// code with chapter and verse, e.g. `JHN_3_16`; older ones packed it as
/// book(3) + chapter(3) + verse(3) digits, e.g. `001001016`.
fn parse_gepi(gepi: &str, index: usize) -> (i32, i32) {
    let fallback = (1, index as i32 + 1);

    let mut parts = gepi.rsplit('_');
    if let (Some(verse), Some(chapter)) = (parts.next(), parts.next())
        && let (Ok(verse), Ok(chapter)) = (verse.parse(), chapter.parse())
    {
        return (chapter, verse);
    }

    if gepi.len() < 6 {
        return fallback;
    }
    let tail = &gepi[gepi.len() - 6..];
    (
        tail[..3].parse().unwrap_or(fallback.0),
        tail[3..].parse().unwrap_or(fallback.1),
    )
}

/// Autocomplete suggestions from the legacy API, filtered to references.
pub async fn fetch_suggestions(term: &str) -> Result<Vec<LegacySuggestion>, String> {
    if term.chars().count() < 2 {
        return Ok(Vec::new());
    }

    let url = format!(
        "{}/kereses/suggest?term={}",
        legacy_api_url(),
        urlencoding::encode(term)
    );
    // Autocomplete is public — no key needed.
    let suggestions: Vec<LegacySuggestion> = get_json(&url, Upstream::Szentiras, None).await?;

    Ok(suggestions
        .into_iter()
        .filter(|s| s.cat == "ref")
        .map(|s| LegacySuggestion {
            label: map_suggestion_label(&s.label),
            link: map_suggestion_label(&s.link),
            cat: s.cat,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_gepi_locations() {
        // Current USX form.
        assert_eq!(parse_gepi("JHN_3_16", 0), (3, 16));
        assert_eq!(parse_gepi("1CO_13_10", 2), (13, 10));
        // Legacy all-digit form.
        assert_eq!(parse_gepi("001001016", 0), (1, 16));
        assert_eq!(parse_gepi("043003016", 7), (3, 16));
        // Too short, or non-numeric: fall back to 1 and the verse's position.
        assert_eq!(parse_gepi("12", 4), (1, 5));
        assert_eq!(parse_gepi("00100xxxx", 2), (1, 3));
        assert_eq!(parse_gepi("JHN_x_y", 1), (1, 2));
    }

    #[test]
    fn a_parsed_reference_covers_its_verses() {
        let parsed = |chapter_to, verse_from, verse_to| V2ParsedRef {
            book: "jn".to_string(),
            book_id: 43,
            chapter_from: 3,
            chapter_to,
            verse_from,
            verse_to,
        };
        // Jn 3,16
        let one = parsed(None, Some(16), None);
        assert!(covers(&one, 3, 16) && !covers(&one, 3, 15) && !covers(&one, 3, 17));
        // Jn 3,16-18
        let range = parsed(None, Some(16), Some(18));
        assert!(covers(&range, 3, 16) && covers(&range, 3, 18) && !covers(&range, 3, 19));
        // Jn 3
        let chapter = parsed(None, None, None);
        assert!(covers(&chapter, 3, 1) && covers(&chapter, 3, 36));
        // Jn 3,16-4,2
        let across = parsed(Some(4), Some(16), Some(2));
        assert!(!covers(&across, 3, 15) && covers(&across, 3, 36));
        assert!(covers(&across, 4, 2) && !covers(&across, 4, 3));
        // Jn 3-4
        let chapters = parsed(Some(4), None, None);
        assert!(covers(&chapters, 3, 1) && covers(&chapters, 4, 54));

        assert_eq!(OSIS_BOOKS[one.book_id as usize - 1], "John");
    }

    #[test]
    fn strips_markup_from_verse_text() {
        assert_eq!(
            clean_verse_text("<h2>Heading</h2>In the <i>beginning</i><br/>God"),
            "In the beginningGod"
        );
    }
}
