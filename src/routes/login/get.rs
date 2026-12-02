//! src/routes/login/get.rs
use actix_web::http::header::ContentType;
use actix_web::{HttpResponse, web};
use actix_web::cookie::Cookie;
use actix_web::cookie::time::Duration;
use actix_web::HttpRequest;
use actix_web_flash_messages::{IncomingFlashMessages, Level};
use secrecy::ExposeSecret;
use std::fmt::Write;

pub async fn login_form(
    flash_messages: IncomingFlashMessages
) -> HttpResponse {
    let mut error_html = String::new();
    for m in flash_messages.iter() {
        writeln!(error_html, "<p><i>{}</i></p>", m.content()).unwrap();
    }

    let mut response = HttpResponse::Ok()
        .content_type(ContentType::html())
        .body(include_str!("login.html").replacen(
            "<form",
            &format!("{error_html}\n        <form"),
            1,
        ));

    response
        .add_removal_cookie(&Cookie::new("flash", ""))
        .unwrap();
    response
}
