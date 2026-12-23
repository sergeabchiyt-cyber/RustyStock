//! Styles, scripts and fonts, compiled into the binary.

use axum::{
    extract::Path,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use sha2::{Digest, Sha256};
use std::sync::LazyLock;

macro_rules! files {
    ($($name:literal: $kind:literal),* $(,)?) => {
        const FILES: &[(&str, &str, &[u8])] = &[
            $(($name, $kind, include_bytes!(concat!("../../assets/", $name)))),*
        ];
    };
}

files! {
    "app.css": "text/css; charset=utf-8",
    "app.js": "text/javascript; charset=utf-8",
    "chart.js": "text/javascript; charset=utf-8",
    "logo.svg": "image/svg+xml",
    "fonts/archivo-latin.woff2": "font/woff2",
    "fonts/archivo-latin-ext.woff2": "font/woff2",
    "fonts/readex-pro-arabic.woff2": "font/woff2",
}

/// Changes whenever any asset does, so browsers can cache them for good.
pub static VERSION: LazyLock<String> = LazyLock::new(|| {
    let mut hash = Sha256::new();
    for (_, _, bytes) in FILES {
        hash.update(bytes);
    }
    hex::encode(&hash.finalize()[..6])
});

pub fn url(name: &str) -> String {
    format!("/assets/{name}?v={}", *VERSION)
}

pub async fn serve(Path(path): Path<String>) -> Response {
    match FILES.iter().find(|(name, ..)| *name == path) {
        Some((_, kind, bytes)) => (
            [
                (header::CONTENT_TYPE, *kind),
                (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
            ],
            *bytes,
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}
