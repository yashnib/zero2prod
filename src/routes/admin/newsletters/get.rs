use actix_web::http::header::ContentType;
use actix_web::HttpResponse;
use actix_web_flash_messages::IncomingFlashMessages;
use std::fmt::Write;

pub async fn get_newsletter_form(flash_messages: IncomingFlashMessages) -> HttpResponse {
    let mut messages_html = String::new();
    for message in flash_messages.iter() {
        write!(messages_html, "<p><i>{}</i></p>", htmlescape::encode_minimal(message.content())).unwrap();
    }
    
    let idempotency_key = uuid::Uuid::new_v4();
    HttpResponse::Ok()
    .content_type(ContentType::html())
    .body(format!(
        r#"
        {messages_html}
        <h1>Send a newsletter issue</h1>
        <form action="/admin/newsletters" method="post">
            <input type="hidden" name="idempotency_key" value="{idempotency_key}">
            <label>Title
                <input type="text" name="title" required>
            </label>
            <label>Plain-text content
                <textarea name="text_content" required></textarea>
            </label>
            <label>HTML content
                <textarea name="html_content" required></textarea>
            </label>
            <button type="submit">Send newsletter</button>
        </form>
        "#,
    ))
}