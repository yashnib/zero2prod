use crate::helpers::{assert_is_redirect_to, spawn_app, ConfirmationLinks, TestApp};
use uuid::Uuid;
use wiremock::matchers::{any, method, path};
use wiremock::{Mock, ResponseTemplate};
use zero2prod::issue_delivery_worker::{try_execute_task, ExecutionOutcome};
use std::time::Duration;
use fake::faker::internet::en::SafeEmail;
use fake::faker::name::en::Name;
use fake::Fake;
use wiremock::MockBuilder;

#[tokio::test]
async fn requests_missing_authorization_are_rejected() {
    let app = spawn_app().await;
}

#[tokio::test]
async fn newsletters_are_not_delivered_to_unconfirmed_subscribers() {
    // Arrange
    let app = spawn_app().await;

    create_unconfirmed_subscriber(&app).await;

    let login_body = serde_json::json!({
        "username": &app.test_user.username,
        "password": &app.test_user.password
    });
    let response = app.post_login(&login_body).await;
    assert_is_redirect_to(&response, "/admin/dashboard");

    Mock::given(any())
        .respond_with(ResponseTemplate::new(200))
        // We assert that no request is fired at Postmark!
        .expect(0)
        .mount(&app.email_server)
        .await;

    let idempotency_key = Uuid::new_v4().to_string();
    let newsletter_request_body = [
        ("title", "Newsletter title"),
        ("text_content", "Newsletter body as plain text"),
        ("html_content", "<p>Newsletter body as HTML</p>"),
        ("idempotency_key", idempotency_key.as_str()),
    ];
    let response = app.post_newsletters(&newsletter_request_body).await;

    // Assert
    assert_is_redirect_to(&response, "/admin/newsletters");
    app.dispatch_all_pending_emails().await;
    let html = app.get_publish_newsletter_html().await;
    assert!(html.contains("<p><i>The newsletter issue has been published!</i></p>"));
    // Mock verifies on Drop that we haven't sent the newsletter email
}
/// Use the public API of the application under test to create
/// an unconfirmed subscriber.
async fn create_unconfirmed_subscriber(app: &TestApp) -> ConfirmationLinks {
    let name: String = Name().fake();
    let email: String = SafeEmail().fake();
    let body = serde_urlencoded::to_string(&serde_json::json!({
"name": name,
"email": email
}))
        .unwrap();

    let _mock_guard = Mock::given(path("/email"))
        .and(method("POST"))
        .respond_with(ResponseTemplate::new(200))
        .named("Create unconfirmed subscriber")
        .expect(1)
        .mount_as_scoped(&app.email_server)
        .await;

    app.post_subscriptions(body.into())
        .await
        .error_for_status()
        .unwrap();

    let requests = app.email_server.received_requests().await.unwrap();
    let email_request = requests.last().expect("Missing confirmation email");
    app.get_confirmation_links(email_request)
}

async fn create_confirmed_subscriber(app: &TestApp) {
    let confirmation_links = create_unconfirmed_subscriber(app).await;
    let response = reqwest::get(confirmation_links.html)
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
}
#[tokio::test]
async fn newsletters_are_delivered_to_confirmed_subscribers() {
    let app = spawn_app().await;

    create_confirmed_subscriber(&app).await;

    let login_body = serde_json::json!({
        "username": &app.test_user.username,
        "password": &app.test_user.password
    });

    let response = app.post_login(&login_body).await;
    assert_is_redirect_to(&response, "/admin/dashboard");

    Mock::given(path("/email"))
        .and(method("POST"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&app.email_server)
        .await;

    let idempotency_key = Uuid::new_v4().to_string();
    let newsletter_request_body = [
        ("title", "Newsletter title"),
        ("text_content", "Newsletter body as plain text"),
        ("html_content", "<p>Newsletter body as HTML</p>"),
        ("idempotency_key", idempotency_key.as_str()),
    ];

    let response = app.post_newsletters(&newsletter_request_body).await;

    assert_is_redirect_to(&response, "/admin/newsletters");
    app.dispatch_all_pending_emails().await;
}

#[tokio::test]
async fn newsletters_returns_400_for_invalid_data() {
    // Arrange
    let app = spawn_app().await;

    let login_body = serde_json::json!({
        "username": &app.test_user.username,
        "password": &app.test_user.password
    });

    let response = app.post_login(&login_body).await;
    assert_is_redirect_to(&response, "/admin/dashboard");

    let test_cases = vec![
        (
            vec![
                ("text_content", "Newsletter body as plain text"),
                ("html_content", "<p>Newsletter body as HTML</p>"),
            ],
            "missing title",
        ),
        (vec![("title", "Newsletter!")], "missing content"),
    ];

    for (mut invalid_body, error_message) in test_cases {
        let idempotency_key = Uuid::new_v4().to_string();
        invalid_body.push(("idempotency_key", idempotency_key.as_str()));
        let response = app.post_newsletters(&invalid_body).await;

        assert_eq!(
            400,
            response.status().as_u16(),
            "The API did not fail with 400 Bad Request when the payload was {}.",
            error_message
        );
    }
}

#[tokio::test]
async fn request_missing_authorization_are_rejected() {
    let app = spawn_app().await;

    let response = app.api_client
        .post(&format!("{}/admin/newsletters", &app.address))
        .form(&[
            ("title", "Newsletter title"),
            ("text_content", "Newsletter body as plain text"),
            ("html_content", "<p>Newsletter body as HTML</p>"),
            ("idempotency_key", Uuid::new_v4().to_string().as_str()),
        ])
        .send()
        .await
        .expect("Failed to execute request.");

    // Assert
    assert_is_redirect_to(&response, "/login");

}

#[tokio::test]
async fn non_existing_user_is_rejected() {
    let app = spawn_app().await;

    let login_body = serde_json::json!({
        "username": &app.test_user.username,
        "password": Uuid::new_v4().to_string()
    });

    let response = app.post_login(&login_body).await;
    assert_is_redirect_to(&response, "/login");

    let response = app.api_client
        .post(&format!("{}/admin/newsletters", &app.address))
        .form(&[
            ("title", "Newsletter title"),
            ("text_content", "Newsletter body as plain text"),
            ("html_content", "<p>Newsletter body as HTML</p>"),
            ("idempotency_key", Uuid::new_v4().to_string().as_str()),
        ])
        .send()
        .await
        .expect("Failed to execute request.");

    assert_is_redirect_to(&response, "/login");
}

#[tokio::test]
async fn invalid_password_is_rejected() {
    let app = spawn_app().await;

    let login_body = serde_json::json!({
        "username": &app.test_user.username,
        "password": Uuid::new_v4().to_string()
    });

    let response = app.post_login(&login_body).await;
    assert_is_redirect_to(&response, "/login");

    let response = app.api_client
        .post(&format!("{}/admin/newsletters", &app.address))
        .form(&[
            ("title", "Newsletter title"),
            ("text_content", "Newsletter body as plain text"),
            ("html_content", "<p>Newsletter body as HTML</p>"),
            ("idempotency_key", Uuid::new_v4().to_string().as_str()),
        ])
        .send()
        .await
        .expect("Failed to execute request.");

    assert_is_redirect_to(&response, "/login");

}

#[tokio::test]
async fn newsletter_creation_is_idempotent() {
    // Arrange
    let app = spawn_app().await;
    create_confirmed_subscriber(&app).await;
    app.test_user.login(&app).await;
    Mock::given(path("/email"))
        .and(method("POST"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&app.email_server)
        .await;
    // Act - Part 1 - Submit newsletter form
    let newsletter_request_body = serde_json::json!({
        "title": "Newsletter title",
        "text_content": "Newsletter body as plain text",
        "html_content": "<p>Newsletter body as HTML</p>",
        // We expect the idempotency key as part of the
        // form data, not as an header
        "idempotency_key": uuid::Uuid::new_v4().to_string()
});

    let response = app.post_publish_newsletter(&newsletter_request_body).await;
    assert_is_redirect_to(&response, "/admin/newsletters");
    // Act - Part 2 - Follow the redirect
    let html_page = app.get_publish_newsletter_html().await;
    assert!(
        html_page.contains("<p><i>The newsletter issue has been published!</i></p>")
    );

    // Act - Part 3 - Submit newsletter form **again**
    let response = app.post_publish_newsletter(&newsletter_request_body).await;
    assert_is_redirect_to(&response, "/admin/newsletters");
    // Act - Part 4 - Follow the redirect
    let html_page = app.get_publish_newsletter_html().await;
    assert!(
        html_page.contains("<p><i>The newsletter issue has been published!</i></p>")
    );
    app.dispatch_all_pending_emails().await;
    // Mock verifies on Drop that we have sent the newsletter email **once**
}

#[tokio::test]
async fn concurrent_form_submission_submission_is_handled_gracefully() {
    let app = spawn_app().await;
    create_confirmed_subscriber(&app).await;
    app.test_user.login(&app).await;
    Mock::given(path("/email"))
    .and(method("POST"))
    .respond_with(ResponseTemplate::new(200))
    .expect(1)
    .mount(&app.email_server)
    .await;

    let newsletter_request_body = serde_json::json!({
        "title": "Newsletter title",
        "text_content": "Newsletter body as plain text",
        "html_content": "<p>Newsletter body as HTML</p>",
        "idempotency_key": Uuid::new_v4().to_string()
    });

    let response1 = app.post_publish_newsletter(&newsletter_request_body);
    let response2 = app.post_publish_newsletter(&newsletter_request_body);
    let (response1, response2) = tokio::join!(response1, response2);

    assert_is_redirect_to(&response1, "/admin/newsletters");
    assert_is_redirect_to(&response2, "/admin/newsletters");
    assert_eq!(response1.text().await.unwrap(), response2.text().await.unwrap());
    app.dispatch_all_pending_emails().await;
}

fn when_sending_an_email() -> MockBuilder {
    Mock::given(path("/email")).and(method("POST"))
}

#[tokio::test]
async fn transient_errors_do_not_cause_duplicate_deliveries_on_retries() {
    // Arrange
    let app = spawn_app().await;
    let newsletter_request_body = serde_json::json!({
"title": "Newsletter title",
"text_content": "Newsletter body as plain text",
"html_content": "<p>Newsletter body as HTML</p>",
"idempotency_key": uuid::Uuid::new_v4().to_string()
});
    // Two subscribers instead of one!
    create_confirmed_subscriber(&app).await;
    create_confirmed_subscriber(&app).await;
    app.test_user.login(&app).await;
    // Part 1 - Submit newsletter form
    // Email delivery fails for the second subscriber
    when_sending_an_email()
        .respond_with(ResponseTemplate::new(200))
        .up_to_n_times(1)
        .expect(1)
        .mount(&app.email_server)
        .await;
    when_sending_an_email()
        .respond_with(ResponseTemplate::new(500))
        .up_to_n_times(1)
        .expect(1)
        .mount(&app.email_server)
        .await;
    let response = app.post_publish_newsletter(&newsletter_request_body).await;
    assert_is_redirect_to(&response, "/admin/newsletters");
    let first = try_execute_task(&app.db_pool, &app.email_client).await.unwrap();
    assert!(matches!(first, ExecutionOutcome::TaskCompleted));
    assert!(try_execute_task(&app.db_pool, &app.email_client).await.is_err());
    // Part 2 - Retry submitting the form
    // Email delivery will succeed for both subscribers now
    when_sending_an_email()
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .named("Delivery retry")
        .mount(&app.email_server)
        .await;
    let response = app.post_publish_newsletter(&newsletter_request_body).await;
    assert_is_redirect_to(&response, "/admin/newsletters");
    app.dispatch_all_pending_emails().await;
    // Mock verifies on Drop that we did not send out duplicates
}

