//! Editing a recording's YouTube video from Metocast, before or after it was uploaded: its title,
//! description and language, and caption tracks from a file or from the live transcript.

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use chrono::{DateTime, TimeDelta, Utc};
use metocast_core::transcription::{OPENAI_CONFIG_KEY, OpenAiConfig};
use metocast_transcription::captions::{CaptionOptions, Cue, build_cues, parse_cues, render_vtt};
use metocast_transcription::segmenter::Segment;
use serde::Deserialize;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::connectors::youtube;
use crate::database::settings;
use crate::media::is_language;
use crate::models::recording::Recording;
use crate::server::AppState;
use crate::transcription::captions_job;

/// What the recording's YouTube video should say. The recording's own texts win over its event's;
/// blank ones are `None`.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct VideoDetails {
    pub title: Option<String>,
    pub description: Option<String>,
    pub title_en: Option<String>,
    pub description_en: Option<String>,
    pub language: String,
}

impl VideoDetails {
    /// # Errors
    /// Returns the database error; a missing recording is `RowNotFound`.
    pub async fn load(pool: &PgPool, recording_id: Uuid) -> Result<Self, sqlx::Error> {
        sqlx::query_as(
            "SELECT COALESCE(NULLIF(r.custom_title, ''), NULLIF(e.computed_title, ''), \
                             NULLIF(e.title, '')) AS title, \
                    COALESCE(NULLIF(r.custom_description, ''), NULLIF(e.description, '')) \
                        AS description, \
                    COALESCE(NULLIF(r.custom_title_en, ''), NULLIF(e.computed_title_en, ''), \
                             NULLIF(e.title_en, '')) AS title_en, \
                    NULLIF(r.custom_description_en, '') AS description_en, \
                    r.language \
             FROM recordings r LEFT JOIN events e ON e.id = r.event_id WHERE r.id = $1",
        )
        .bind(recording_id)
        .fetch_one(pool)
        .await
    }
}

fn refuse(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

fn database_error(e: &sqlx::Error) -> Response {
    if matches!(e, sqlx::Error::RowNotFound) {
        return refuse(StatusCode::NOT_FOUND, "Recording not found");
    }
    tracing::error!("recording youtube: {e}");
    refuse(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string())
}

// ── Details ─────────────────────────────────────────────────────────────────

/// A field left out keeps its value; a blank text goes back to the event's.
#[derive(Debug, Deserialize)]
pub struct UpdateRecording {
    custom_title: Option<String>,
    custom_description: Option<String>,
    custom_title_en: Option<String>,
    custom_description_en: Option<String>,
    language: Option<String>,
}

/// `PUT /api/recordings/{id}`: the title, description and language of the recording's video.
/// Changes only what is stored; [`push_route`] sends it to a video already on YouTube.
pub async fn update_route(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<UpdateRecording>,
) -> Response {
    if let Some(language) = &body.language
        && !is_language(language)
    {
        return refuse(StatusCode::BAD_REQUEST, "language_invalid");
    }
    let updated = sqlx::query_as::<_, Recording>(
        "UPDATE recordings SET \
             custom_title = NULLIF(COALESCE($2, custom_title), ''), \
             custom_description = NULLIF(COALESCE($3, custom_description), ''), \
             custom_title_en = NULLIF(COALESCE($4, custom_title_en), ''), \
             custom_description_en = NULLIF(COALESCE($5, custom_description_en), ''), \
             language = COALESCE($6, language), updated_at = now() \
         WHERE id = $1 RETURNING *",
    )
    .bind(id)
    .bind(body.custom_title.as_deref().map(str::trim))
    .bind(body.custom_description.as_deref().map(str::trim))
    .bind(body.custom_title_en.as_deref().map(str::trim))
    .bind(body.custom_description_en.as_deref().map(str::trim))
    .bind(&body.language)
    .fetch_one(&state.pool)
    .await;
    let mut recording = match updated {
        Ok(recording) => recording,
        Err(e) => return database_error(&e),
    };
    match sqlx::query_as("SELECT * FROM recording_uploads WHERE recording_id = $1")
        .bind(id)
        .fetch_all(&state.pool)
        .await
    {
        Ok(uploads) => recording.uploads = uploads,
        Err(e) => return database_error(&e),
    }
    Json(recording).into_response()
}

/// `POST /api/recordings/{id}/youtube`: sends the stored title, description and language to the
/// video that is already on YouTube.
pub async fn push_route(State(state): State<AppState>, Path(id): Path<Uuid>) -> Response {
    let details = match VideoDetails::load(&state.pool, id).await {
        Ok(details) => details,
        Err(e) => return database_error(&e),
    };
    let video_id = match captions_job::youtube_video(&state.pool, id).await {
        Ok(Some(video_id)) => video_id,
        Ok(None) => return refuse(StatusCode::CONFLICT, "not_uploaded"),
        Err(e) => return database_error(&e),
    };
    let Some(token) = youtube::load_tokens(&state.pool).await else {
        return refuse(StatusCode::CONFLICT, "youtube_not_connected");
    };
    match youtube::update_video(&token.access_token, &video_id, &details).await {
        Ok(()) => {
            tracing::info!(recording = %id, %video_id, "YouTube video details updated");
            Json(json!({ "videoId": video_id })).into_response()
        }
        Err(e) => {
            tracing::warn!(recording = %id, %video_id, "YouTube video details refused: {e:#}");
            refuse(StatusCode::BAD_GATEWAY, &e.to_string())
        }
    }
}

// ── Captions ────────────────────────────────────────────────────────────────

#[derive(sqlx::FromRow)]
struct Timing {
    file_path: String,
    source: String,
    duration_seconds: f64,
    detected_at: DateTime<Utc>,
}

impl Timing {
    async fn load(pool: &PgPool, id: Uuid) -> Result<Self, sqlx::Error> {
        sqlx::query_as(
            "SELECT file_path, source, duration_seconds, detected_at FROM recordings WHERE id = $1",
        )
        .bind(id)
        .fetch_one(pool)
        .await
    }

    /// When the recorder started, or `None` for a file whose first frame has no known clock time:
    /// one the Media page made (cut and re-timed), or one with no length. A recorder's file is
    /// last written when it stops, and is detected right after; the earlier of the two is taken,
    /// since an untracked file can be found late. One added by hand (`manual`) may be an edited
    /// export, so its times say nothing.
    fn started_at(&self, last_written: Option<DateTime<Utc>>) -> Option<DateTime<Utc>> {
        if !["obs", "rodecaster"].contains(&self.source.as_str()) || self.duration_seconds <= 0.0 {
            return None;
        }
        let stopped = last_written.map_or(self.detected_at, |at| at.min(self.detected_at));
        Some(stopped - TimeDelta::milliseconds(millis(self.duration_seconds)))
    }
}

#[derive(Debug, Deserialize)]
pub struct AddSubtitles {
    /// `en`, `hu`, …
    language: String,
    /// The `.srt` or `.vtt` file's text.
    text: String,
    /// Added to every caption's time; negative shows them earlier.
    #[serde(default)]
    offset_seconds: f64,
}

/// `POST /api/recordings/{id}/subtitles`: keeps a caption file as the recording's track in its
/// language and sends it to YouTube.
pub async fn subtitles_route(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<AddSubtitles>,
) -> Response {
    if !is_language(&body.language) {
        return refuse(StatusCode::BAD_REQUEST, "language_invalid");
    }
    let timing = match Timing::load(&state.pool, id).await {
        Ok(timing) => timing,
        Err(e) => return database_error(&e),
    };
    let cues = match parse_cues(&body.text) {
        Ok(cues) => cues,
        Err(e) => return refuse(StatusCode::BAD_REQUEST, &e),
    };
    let offset_ms = millis(body.offset_seconds);
    let cues = place(cues, offset_ms, timing.duration_seconds);
    keep_and_send(&state, id, &body.language, &cues, offset_ms).await
}

#[derive(Debug, Default, Deserialize)]
pub struct FromTranscript {
    /// How far the live translation trails the speech; the OpenAI connector's lag when left out.
    delay_seconds: Option<f64>,
}

/// `POST /api/recordings/{id}/subtitles/from-transcript`: English captions from the live
/// transcript lines spoken while the recording ran, cleaned-up text first. Nothing goes to OpenAI.
pub async fn from_transcript_route(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(body): Json<FromTranscript>,
) -> Response {
    let delay_ms = match body.delay_seconds {
        Some(seconds) => millis(seconds),
        None => default_delay_ms(&state.pool).await,
    };
    match live_captions(&state.pool, id, delay_ms).await {
        Ok(Some(cues)) if cues.is_empty() => refuse(StatusCode::CONFLICT, "no_live_transcript"),
        Ok(Some(cues)) => keep_and_send(&state, id, "en", &cues, -delay_ms).await,
        Ok(None) => refuse(StatusCode::CONFLICT, "recording_start_unknown"),
        Err(e) => database_error(&e),
    }
}

/// Whether [`from_transcript_route`] would find lines for this recording.
pub async fn has_live_transcript(pool: &PgPool, id: Uuid) -> bool {
    let delay_ms = default_delay_ms(pool).await;
    match live_captions(pool, id, delay_ms).await {
        Ok(cues) => cues.is_some_and(|cues| !cues.is_empty()),
        Err(e) => {
            tracing::warn!(recording = %id, "captions: cannot look for a live transcript: {e}");
            false
        }
    }
}

async fn default_delay_ms(pool: &PgPool) -> i64 {
    let config: OpenAiConfig = settings::get_json(pool, OPENAI_CONFIG_KEY).await;
    i64::try_from(config.lag_ms).unwrap_or(0)
}

/// The live transcript as captions for the recording, moved `delay_ms` earlier. `None` when the
/// recording's start is unknown.
async fn live_captions(
    pool: &PgPool,
    id: Uuid,
    delay_ms: i64,
) -> Result<Option<Vec<Cue>>, sqlx::Error> {
    let timing = Timing::load(pool, id).await?;
    let last_written = tokio::fs::metadata(&timing.file_path)
        .await
        .and_then(|meta| meta.modified())
        .map(DateTime::<Utc>::from)
        .ok();
    let Some(start) = timing.started_at(last_written) else {
        return Ok(None);
    };
    let from = start + TimeDelta::milliseconds(delay_ms);
    let to = from + TimeDelta::milliseconds(millis(timing.duration_seconds));
    // By time alone: a transcript restarted mid-service is several sessions, and one started
    // without an event belongs to none.
    let lines: Vec<(DateTime<Utc>, DateTime<Utc>, String)> = sqlx::query_as(
        "SELECT started_at, ended_at, COALESCE(clean_text, text) FROM transcript_segments \
         WHERE ended_at > $1 AND started_at < $2 ORDER BY started_at, seq",
    )
    .bind(from)
    .bind(to)
    .fetch_all(pool)
    .await?;
    Ok(Some(place(
        transcript_cues(&lines, from),
        0,
        timing.duration_seconds,
    )))
}

/// Bounded to some 30 years: a caller's absurd offset must not overflow a date.
fn millis(seconds: f64) -> i64 {
    (seconds * 1_000.0).round().clamp(-1e12, 1e12) as i64
}

/// Caption cues of transcript lines, timed from `zero`.
fn transcript_cues(
    lines: &[(DateTime<Utc>, DateTime<Utc>, String)],
    zero: DateTime<Utc>,
) -> Vec<Cue> {
    let at = |time: DateTime<Utc>| u64::try_from((time - zero).num_milliseconds()).unwrap_or(0);
    let segments: Vec<Segment> = lines
        .iter()
        .zip(1..)
        .filter(|((_, _, text), _)| !text.trim().is_empty())
        .map(|((start, end, text), seq)| Segment {
            seq,
            start_ms: at(*start),
            end_ms: at(*end),
            text: text.trim().to_string(),
        })
        .collect();
    build_cues(&segments, &CaptionOptions::default())
}

/// `cues` moved by `offset_ms` and clipped to the recording, when its length is known.
fn place(cues: Vec<Cue>, offset_ms: i64, duration_seconds: f64) -> Vec<Cue> {
    let length = if duration_seconds > 0.0 {
        millis(duration_seconds)
    } else {
        i64::MAX
    };
    let moved = |ms: u64| {
        i64::try_from(ms)
            .unwrap_or(i64::MAX)
            .saturating_add(offset_ms)
            .clamp(0, length)
    };
    cues.into_iter()
        .filter_map(|cue| {
            let (start, end) = (moved(cue.start_ms), moved(cue.end_ms));
            (end > start).then_some(Cue {
                start_ms: start.unsigned_abs(),
                end_ms: end.unsigned_abs(),
                text: cue.text,
            })
        })
        .collect()
}

/// Keeps `cues` as the recording's track in `language`, replacing the one there, and sends it to
/// the video if there is one; otherwise it goes up when the upload finishes.
async fn keep_and_send(
    state: &AppState,
    id: Uuid,
    language: &str,
    cues: &[Cue],
    offset_ms: i64,
) -> Response {
    if cues.is_empty() {
        return refuse(StatusCode::BAD_REQUEST, "subtitles_outside_recording");
    }
    // The AI captions are English too: a waiting or failed job is no longer needed, and a running
    // one would replace this track when it ends.
    if language == "en" {
        match captions_job::withdraw(&state.pool, id).await {
            Ok(true) => {}
            Ok(false) => return refuse(StatusCode::CONFLICT, "captions_running"),
            Err(e) => return database_error(&e),
        }
    }
    let vtt = render_vtt(cues);
    if let Err(e) = captions_job::store_vtt(&state.pool, id, language, &vtt, offset_ms).await {
        return database_error(&e);
    }
    let sent = match captions_job::send_track(&state.pool, id, language).await {
        Ok(sent) => sent,
        Err(e) => {
            tracing::warn!(recording = %id, language, "captions: not sent: {e:#}");
            return refuse(StatusCode::BAD_GATEWAY, &e.to_string());
        }
    };
    Json(json!({ "language": language, "captions": cues.len(), "sentToYoutube": sent }))
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone as _;

    fn cue(start_ms: u64, end_ms: u64) -> Cue {
        Cue {
            start_ms,
            end_ms,
            text: "words".to_string(),
        }
    }

    fn noon() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 20, 12, 0, 0).unwrap()
    }

    fn recording(source: &str) -> Timing {
        Timing {
            file_path: String::new(),
            source: source.to_string(),
            duration_seconds: 3_600.0,
            detected_at: noon(),
        }
    }

    #[test]
    fn captions_move_and_stay_inside_the_recording() {
        let cues = vec![cue(500, 1_500), cue(5_000, 9_000), cue(20_000, 21_000)];
        let placed = place(cues.clone(), -2_000, 6.0);
        assert_eq!(placed, [cue(3_000, 6_000)]);
        assert_eq!(place(cues.clone(), 0, 0.0), cues, "no known length");
        assert_eq!(place(vec![cue(500, 1_500)], -1_000, 6.0), [cue(0, 500)]);
        assert!(place(cues, millis(f64::MAX), 6.0).is_empty());
        assert!(noon() + TimeDelta::milliseconds(-millis(f64::MIN)) > noon());
    }

    #[test]
    fn a_recording_starts_its_length_before_it_stopped() {
        let hour = TimeDelta::hours(1);
        assert_eq!(recording("obs").started_at(None), Some(noon() - hour));
        // Found a day later: the file says when the recorder stopped.
        let written = noon() - TimeDelta::days(1);
        assert_eq!(
            recording("obs").started_at(Some(written)),
            Some(written - hour)
        );
        assert_eq!(recording("program").started_at(None), None);
        assert_eq!(recording("manual").started_at(None), None);
    }

    #[test]
    fn transcript_lines_are_timed_from_the_recording() {
        let at = |s| noon() + TimeDelta::seconds(s);
        let lines = [
            (at(-1), at(2), "Grace to you.".to_string()),
            (at(4), at(6), String::new()),
            (at(10), at(12), "Let us pray.".to_string()),
        ];
        let cues = transcript_cues(&lines, noon());
        assert_eq!(cues.len(), 2, "a line the clean-up dropped has no caption");
        assert_eq!((cues[0].start_ms, cues[0].end_ms), (0, 2_000));
        assert_eq!(cues[1].start_ms, 10_000);
    }

    /// With `METOCAST_TEST_DATABASE_URL` (a scratch database): a recording's own texts win over its
    /// event's, live lines become captions by the clock, and a failed AI job makes way for them.
    #[tokio::test]
    async fn a_recording_takes_its_texts_and_captions_from_what_is_stored() {
        let Ok(url) = std::env::var("METOCAST_TEST_DATABASE_URL") else {
            return;
        };
        let pool = PgPool::connect(&url).await.unwrap();
        crate::database::run_migrations(&pool).await.unwrap();
        let event: Uuid = sqlx::query_scalar(
            "INSERT INTO events (title, title_en, description, date_time) \
             VALUES ('Advent', 'Advent', 'Az esemény leírása', now()) RETURNING id",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        // Stopped at noon after an hour, so it started at 11:00.
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO recordings (event_id, file_path, file_name, duration_seconds, \
             detected_at, custom_title, custom_description) \
             VALUES ($1, '/nowhere/a.mp4', 'a.mp4', 3600, '2001-12-20T12:00:00Z', 'Saját', '') \
             RETURNING id",
        )
        .bind(event)
        .fetch_one(&pool)
        .await
        .unwrap();
        let details = VideoDetails::load(&pool, id).await.unwrap();
        assert_eq!(details.title.as_deref(), Some("Saját"));
        assert_eq!(details.description.as_deref(), Some("Az esemény leírása"));
        assert_eq!(details.title_en.as_deref(), Some("Advent"));
        assert_eq!(details.language, "hu");

        assert!(!has_live_transcript(&pool, id).await);
        let session: Uuid = sqlx::query_scalar(
            "INSERT INTO transcript_sessions (started_at) VALUES ('2001-12-20T10:55:00Z') \
             RETURNING id",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO transcript_segments (session_id, seq, started_at, ended_at, text) VALUES \
             ($1, 1, '2001-12-20T10:56:00Z', '2001-12-20T10:56:04Z', 'Before the recording.'), \
             ($1, 2, '2001-12-20T11:00:12.5Z', '2001-12-20T11:00:15.5Z', 'Grace to you.'), \
             ($1, 3, '2001-12-20T12:00:09Z', '2001-12-20T12:00:12Z', 'After it.')",
        )
        .bind(session)
        .execute(&pool)
        .await
        .unwrap();
        let cues = live_captions(&pool, id, 2_500).await.unwrap().unwrap();
        assert_eq!(cues.len(), 1);
        assert_eq!((cues[0].start_ms, cues[0].end_ms), (10_000, 13_000));
        assert!(has_live_transcript(&pool, id).await);

        let queued = |status: &'static str| {
            sqlx::query(
                "INSERT INTO job_queue (queue, job_type, payload, max_attempts, status) \
                 VALUES ('captions', 'youtube.captions', $1, 5, $2)",
            )
            .bind(json!({ "recording_id": id }))
            .bind(status)
            .execute(&pool)
        };
        queued("dead").await.unwrap();
        assert!(captions_job::withdraw(&pool, id).await.unwrap());
        queued("dead").await.unwrap();
        queued("processing").await.unwrap();
        assert!(!captions_job::withdraw(&pool, id).await.unwrap());
        let left: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM job_queue WHERE payload->>'recording_id' = $1",
        )
        .bind(id.to_string())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            left, 2,
            "the first failed job went; nothing goes under a running one"
        );

        for (sql, key) in [
            (
                "DELETE FROM job_queue WHERE payload->>'recording_id' = $1::text",
                id,
            ),
            (
                "DELETE FROM transcript_sessions WHERE id = $1::uuid",
                session,
            ),
            ("DELETE FROM events WHERE id = $1::uuid", event),
        ] {
            sqlx::query(sql)
                .bind(key.to_string())
                .execute(&pool)
                .await
                .unwrap();
        }
    }
}
