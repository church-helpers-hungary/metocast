//! OBS Caption browser source handler.
//!
//! `GET /caption?...` returns the caption bar's HTML for an OBS browser source, without a token.
//! Its logo, `GET /caption/logo`, is `welcome::get_logo_on_light`.

use axum::{extract::Query, response::Html};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct CaptionQuery {
    #[serde(default)]
    bold: String,
    #[serde(default)]
    light: String,
    #[serde(default = "default_color")]
    color: String,
    #[serde(rename = "showLogo", default = "default_show_logo")]
    show_logo: String,
    #[serde(default = "default_resolution")]
    resolution: String,
    #[serde(default)]
    width: Option<u32>,
    #[serde(default)]
    height: Option<u32>,
}

fn default_color() -> String {
    "black".to_string()
}

fn default_show_logo() -> String {
    "visible".to_string()
}

fn default_resolution() -> String {
    "1080p".to_string()
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub async fn caption_handler(Query(params): Query<CaptionQuery>) -> Html<String> {
    // Calculate final dimensions
    let (width, height) = if let (Some(w), Some(h)) = (params.width, params.height) {
        (w, h)
    } else if params.resolution == "4k" {
        (3840, 300)
    } else {
        (1920, 150)
    };

    let text_color = match params.color.as_str() {
        "red" => "#EA0029",
        _ => "#000000",
    };

    let show_logo = params.show_logo == "visible" || params.show_logo == "true";

    // Scale factor: 1 for 1080p, 2 for 4K
    let scale: u32 = if params.resolution == "4k" { 2 } else { 1 };

    let logo_visibility_class = if show_logo {
        "logo-visibility--visible"
    } else {
        "logo-visibility--hidden"
    };

    let logo_html = if show_logo {
        r#"<img id="logo" src="/caption/logo" alt="Logo">"#
    } else {
        ""
    };

    let bold_html = if !params.bold.is_empty() {
        format!(
            r#"<span class="caption" id="text-bold">{}</span>"#,
            html_escape(&params.bold)
        )
    } else {
        String::new()
    };

    let divider_html = if !params.bold.is_empty() && !params.light.is_empty() {
        r#"<span class="caption" id="text-divider"></span>"#.to_string()
    } else {
        String::new()
    };

    let light_html = if !params.light.is_empty() {
        format!(
            r#"<span class="caption" id="text-light">{}</span>"#,
            html_escape(&params.light)
        )
    } else {
        String::new()
    };

    let padding_y = 2 * scale;
    let padding_x = 3 * scale;
    let divider_border = 5 * scale;
    let bar_dot_size = 15 * scale;
    let bar_dot_margin = 16 * scale;

    Html(format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <title>OBS Caption</title>
    <link href="https://fonts.googleapis.com/css2?family=Oswald:wght@300;600&display=swap" rel="stylesheet">
    <style>
        :root {{
            --text-color: {text_color};
        }}

        html, body {{
            height: 100%;
        }}

        body {{
            font-family: 'Oswald', sans-serif;
            display: flex;
            margin: 0;
            padding: {padding_y}rem {padding_x}rem;
            align-items: center;
            box-sizing: border-box;
            width: {width}px;
            height: {height}px;
            overflow: hidden;
        }}

        #logo {{
            flex: 0 0 133.3334vh;
            height: 100%;
            object-fit: contain;
        }}

        .divider {{
            height: 50vh;
            border-right: {divider_border}px solid var(--text-color);
            margin: 0 21.3334vh;
        }}

        .text {{
            display: flex;
            align-items: center;
            flex-grow: 1;
        }}

        .caption {{
            font-size: 26.667vh;
            text-transform: uppercase;
            color: var(--text-color);
        }}

        #text-divider {{
            display: inline-block;
            width: {bar_dot_size}px;
            height: {bar_dot_size}px;
            margin: 0 {bar_dot_margin}px;
            background-color: var(--text-color);
            border-radius: {bar_dot_size}px;
        }}

        #text-bold {{
            font-weight: 600;
        }}

        #text-light {{
            font-weight: 300;
        }}

        body.logo-visibility--hidden #logo,
        body.logo-visibility--hidden .divider {{
            display: none;
        }}
    </style>
</head>
<body class="caption {logo_visibility_class}">
    {logo_html}

    <div class="divider"></div>

    <div class="text">
        {bold_html}
        {divider_html}
        {light_html}
    </div>
</body>
</html>"#
    ))
}
