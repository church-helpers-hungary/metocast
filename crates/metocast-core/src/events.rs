use chrono::{DateTime, Duration, Local, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

const CURRENT_EVENT_WINDOW_MINUTES: i64 = 4 * 60;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventConnection {
    pub platform: String,
    #[serde(alias = "external_id")]
    pub external_id: Option<String>,
    #[serde(alias = "stream_url")]
    pub stream_url: Option<String>,
    #[serde(alias = "event_url")]
    pub event_url: Option<String>,
    /// `not_scheduled`, `failed`, or the platform's own state: `scheduled`, `starting`, `live`,
    /// `ended` (see `connectors::broadcast_status`).
    #[serde(alias = "schedule_status")]
    pub schedule_status: String,
    #[serde(alias = "privacy_status")]
    pub privacy_status: Option<String>,
    pub extra: Option<serde_json::Value>,
}

/// One verse, normalised across the upstream Bible APIs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BibleVerse {
    pub chapter: i32,
    pub verse: i32,
    pub text: String,
}

/// `GET /api/bible/verses`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BiblePassage {
    pub label: String,
    pub verses: Vec<BibleVerse>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BibleReference {
    pub r#type: String,
    pub reference: String,
    pub translation: String,
    pub verses: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub id: Uuid,
    pub title: String,
    #[serde(default)]
    #[serde(alias = "computed_title")]
    pub computed_title: String,
    /// The English sermon title, typed or filled by `POST /api/events/translate-title`.
    #[serde(default)]
    #[serde(alias = "title_en")]
    pub title_en: String,
    /// The English line published to YouTube as the `en` localization; empty publishes none.
    #[serde(default)]
    #[serde(alias = "computed_title_en")]
    pub computed_title_en: String,
    #[serde(alias = "date_time")]
    pub date_time: DateTime<Utc>,
    pub speaker: String,
    pub description: String,
    #[serde(alias = "auto_upload_enabled")]
    pub auto_upload_enabled: bool,
    /// Whether the event's image is sent to YouTube as the broadcast's thumbnail.
    #[serde(default = "enabled")]
    #[serde(alias = "youtube_image_enabled")]
    pub youtube_image_enabled: bool,
    /// How the event's image looks.
    #[serde(default)]
    #[serde(alias = "image_style")]
    pub image_style: ImageStyle,
    #[serde(alias = "created_at")]
    pub created_at: DateTime<Utc>,
    #[serde(alias = "updated_at")]
    pub updated_at: DateTime<Utc>,
    pub connections: Vec<EventConnection>,
    #[serde(alias = "bible_references")]
    pub bible_references: Vec<BibleReference>,
}

impl Event {
    pub fn connection(&self, platform: &str) -> Option<&EventConnection> {
        self.connections
            .iter()
            .find(|connection| connection.platform == platform)
    }

    pub fn published_title(&self) -> &str {
        if self.computed_title.is_empty() {
            &self.title
        } else {
            &self.computed_title
        }
    }

    /// The English title for YouTube, or `None` when the event has none.
    pub fn published_title_en(&self) -> Option<&str> {
        [&self.computed_title_en, &self.title_en]
            .into_iter()
            .map(|title| title.trim())
            .find(|title| !title.is_empty())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventSummary {
    pub id: Uuid,
    pub title: String,
    #[serde(alias = "computed_title")]
    pub computed_title: String,
    #[serde(alias = "date_time")]
    pub date_time: DateTime<Utc>,
    pub speaker: String,
    #[serde(alias = "recording_count")]
    pub recording_count: i64,
    #[serde(alias = "is_completed")]
    pub is_completed: bool,
    #[serde(alias = "created_at")]
    pub created_at: DateTime<Utc>,
    #[serde(alias = "updated_at")]
    pub updated_at: DateTime<Utc>,
    /// Its YouTube and Facebook broadcasts, so a list can link them without loading each event.
    #[serde(default)]
    pub connections: Vec<EventConnection>,
}

pub fn current_event(events: &[EventSummary], now: DateTime<Utc>) -> Option<&EventSummary> {
    let today = now.with_timezone(&Local).date_naive();
    let window = Duration::minutes(CURRENT_EVENT_WINDOW_MINUTES);
    events
        .iter()
        .filter(|event| {
            !event.is_completed
                && event.date_time.with_timezone(&Local).date_naive() == today
                && event.date_time <= now
                && now - event.date_time <= window
        })
        .max_by_key(|event| event.date_time)
        .or_else(|| {
            events
                .iter()
                .filter(|event| !event.is_completed && event.date_time >= now)
                .min_by_key(|event| event.date_time)
        })
        .or_else(|| {
            events
                .iter()
                .filter(|event| {
                    !event.is_completed
                        && event.date_time.with_timezone(&Local).date_naive() == today
                })
                .max_by_key(|event| event.date_time)
        })
}

pub const DEFAULT_TITLE_TEMPLATE: &str =
    "{date|YYYY.MM.DD.} {title}[ | Textus: {textus}][ Lekció: {leckio}][ | {speaker}]";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TitleTemplate {
    pub template: String,
}

impl Default for TitleTemplate {
    fn default() -> Self {
        Self {
            template: DEFAULT_TITLE_TEMPLATE.to_string(),
        }
    }
}

/// The English line's template; `{title}` there is the event's `title_en`.
pub const DEFAULT_TITLE_TEMPLATE_EN: &str =
    "{date|YYYY-MM-DD} {title}[ | Text: {textus}][ | Reading: {leckio}][ | {speaker}]";

/// `title_template_en` in `app_settings`, served by `/api/settings/title-template-en`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TitleTemplateEn {
    pub template: String,
}

impl Default for TitleTemplateEn {
    fn default() -> Self {
        Self {
            template: DEFAULT_TITLE_TEMPLATE_EN.to_string(),
        }
    }
}

fn enabled() -> bool {
    true
}

/// How an event's image looks. The panel puts the text beside the month's photo; the plain one is
/// large type on its own, for a title or photo that makes the panel too busy. `panel` and `plain`
/// alone mean the version each is by default.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ImageStyle {
    /// An event: what the settings say. The settings: the dark panel.
    #[default]
    Default,
    #[serde(alias = "panel")]
    PanelDark,
    PanelLight,
    #[serde(alias = "plain")]
    PlainLight,
    PlainDark,
}

impl ImageStyle {
    /// As the API and the database spell it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::PanelDark => "panel-dark",
            Self::PanelLight => "panel-light",
            Self::PlainLight => "plain-light",
            Self::PlainDark => "plain-dark",
        }
    }

    /// The style `name` spells, or the default for anything else.
    pub fn parse(name: &str) -> Self {
        serde_json::from_value(name.into()).unwrap_or_default()
    }

    /// This style, or `fallback` when it is the default.
    pub fn or(self, fallback: Self) -> Self {
        if self == Self::Default {
            fallback
        } else {
            self
        }
    }
}

/// `POST /api/events/image`: what the event's image shows.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventImage {
    pub title: String,
    #[serde(default)]
    pub speaker: String,
    pub date_time: DateTime<Utc>,
    #[serde(default)]
    pub textus: String,
    #[serde(default)]
    pub leckio: String,
    #[serde(default)]
    pub style: ImageStyle,
}

/// `event_image` in `app_settings`, served by `/api/settings/event-image`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventImageSettings {
    /// Send each event's image to YouTube as the broadcast's thumbnail.
    pub send_to_youtube: bool,
    /// The style of every event that doesn't choose its own.
    #[serde(default)]
    pub style: ImageStyle,
}

impl Default for EventImageSettings {
    fn default() -> Self {
        Self {
            send_to_youtube: true,
            style: ImageStyle::Default,
        }
    }
}

/// `POST /api/events/translate-title`: the Hungarian sermon title to translate.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranslateTitle {
    pub title: String,
}

/// Its answer, for the editor's `titleEn` field.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranslatedTitle {
    pub title_en: String,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct SlideFolder {
    #[serde(default)]
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateConnection {
    pub platform: String,
    pub privacy_status: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateBibleReference {
    pub r#type: String,
    pub reference: Option<String>,
    pub translation: Option<String>,
    pub verses: Option<serde_json::Value>,
}

/// Also an update's body, where a field left out keeps its stored value.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateEvent {
    pub title: String,
    pub computed_title: Option<String>,
    #[serde(default)]
    pub title_en: Option<String>,
    #[serde(default)]
    pub computed_title_en: Option<String>,
    pub date_time: DateTime<Utc>,
    pub speaker: Option<String>,
    pub description: Option<String>,
    pub auto_upload_enabled: Option<bool>,
    /// `None` on update keeps the stored choice; a new event sends its image.
    #[serde(default)]
    pub youtube_image_enabled: Option<bool>,
    /// `None` on update keeps the stored one.
    #[serde(default)]
    pub image_style: Option<ImageStyle>,
    pub connections: Option<Vec<CreateConnection>>,
    pub bible_references: Option<Vec<CreateBibleReference>>,
}

pub type UpdateEvent = CreateEvent;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_styles_read_back_as_they_are_spelled() {
        for style in [
            ImageStyle::Default,
            ImageStyle::PanelDark,
            ImageStyle::PanelLight,
            ImageStyle::PlainLight,
            ImageStyle::PlainDark,
        ] {
            assert_eq!(serde_json::json!(style), style.as_str());
            assert_eq!(ImageStyle::parse(style.as_str()), style);
        }
        assert_eq!(ImageStyle::parse("panel"), ImageStyle::PanelDark);
        assert_eq!(ImageStyle::parse("plain"), ImageStyle::PlainLight);
        assert_eq!(ImageStyle::parse("other"), ImageStyle::Default);
    }

    #[test]
    fn english_title_prefers_the_rendered_line_and_is_none_when_blank() {
        let mut event: Event = serde_json::from_value(serde_json::json!({
            "id": Uuid::nil(), "title": "Hálaadó ünnep", "dateTime": "2026-11-15T09:00:00Z",
            "speaker": "", "description": "", "autoUploadEnabled": false,
            "createdAt": "2026-11-15T09:00:00Z", "updatedAt": "2026-11-15T09:00:00Z",
            "connections": [], "bibleReferences": [],
        }))
        .unwrap();
        assert_eq!(event.published_title_en(), None);
        event.title_en = "Thanksgiving".to_string();
        assert_eq!(event.published_title_en(), Some("Thanksgiving"));
        event.computed_title_en = "2026-11-15 Thanksgiving ".to_string();
        assert_eq!(event.published_title_en(), Some("2026-11-15 Thanksgiving"));
        event.computed_title_en = "  ".to_string();
        assert_eq!(event.published_title_en(), Some("Thanksgiving"));
    }

    #[test]
    fn event_wire_format_stays_camel_case() {
        let timestamp = "2026-01-11T10:00:00Z".parse().unwrap();
        let event = EventSummary {
            id: Uuid::nil(),
            title: "Sunday".to_string(),
            computed_title: String::new(),
            date_time: timestamp,
            speaker: "Speaker".to_string(),
            recording_count: 0,
            is_completed: false,
            created_at: timestamp,
            updated_at: timestamp,
            connections: Vec::new(),
        };
        let value = serde_json::to_value(event).unwrap();
        assert_eq!(value["recordingCount"], 0);
        assert_eq!(value["isCompleted"], false);
        assert!(value.get("recording_count").is_none());
    }
}

/// What one step of an Order of Service shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OrderItemKind {
    /// A song: its deck from the slide folders in `deck_path`, or none (then the title names it).
    Song,
    /// One of the event's own readings (`textus` or `leckio` in `bible_type`), or a reading of
    /// its own in `reference` and `translation`.
    Bible,
    /// A part of the service with no slides, such as a prayer or the sermon.
    Block,
    /// The announcements: `notes` holds the bullet points, one per line, shown as slides.
    Announcements,
    /// A slide of its own, such as the welcome: the title, and `notes` as optional paragraphs,
    /// one per line.
    Text,
}

impl OrderItemKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Song => "song",
            Self::Bible => "bible",
            Self::Block => "block",
            Self::Announcements => "announcements",
            Self::Text => "text",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "song" => Some(Self::Song),
            "bible" => Some(Self::Bible),
            "block" => Some(Self::Block),
            "announcements" => Some(Self::Announcements),
            "text" => Some(Self::Text),
            _ => None,
        }
    }
}

/// One step of an event's Order of Service.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderItem {
    /// Absent for a step added in this edit; kept across edits so the live step survives them.
    #[serde(default)]
    pub id: Option<Uuid>,
    pub kind: OrderItemKind,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub deck_path: Option<String>,
    #[serde(default)]
    pub bible_type: Option<String>,
    /// A Bible step's own reading, when it isn't the event's Textus or Lekció: the reference,
    /// e.g. "Zsolt 23", which the server looks up and stores the verses of.
    #[serde(default)]
    pub reference: Option<String>,
    /// The translation code of `reference`, e.g. `RUF_v2`.
    #[serde(default)]
    pub translation: Option<String>,
    /// For the people leading: the key, the verses to sing, who reads.
    #[serde(default)]
    pub notes: String,
    /// Song: the slide its deck opens at. 1 is the first, -1 the last one with text (a blank
    /// closing slide doesn't count), -2 the one before it. Absent: the first.
    #[serde(default)]
    pub start_slide: Option<i32>,
}

/// `GET`/`PUT /api/events/{id}/order`: the whole list, in order.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EventOrder {
    pub items: Vec<OrderItem>,
}

/// The step the Order of Service is on, pushed as `order.state`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderPosition {
    pub event_id: Uuid,
    pub item_id: Uuid,
}
