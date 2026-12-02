# Zero to Production in Rust

A newsletter application built while working through *Zero to Production in Rust*. It uses Actix Web for the HTTP server, PostgreSQL for application data, Redis for sessions, and a background worker for newsletter delivery.

The application accepts subscriptions, sends confirmation emails, and lets authenticated administrators queue newsletter issues for confirmed subscribers. Each issue is stored with one delivery task per recipient; the worker processes those tasks separately from the publishing request. Publishing requests use an idempotency key to recognize retries.

## Prerequisites

- Rust and Cargo, with a toolchain that supports the 2024 edition
- Docker, for the local PostgreSQL and Redis setup scripts
- SQLx CLI with PostgreSQL support:

  ```sh
  cargo install --version='~0.8' sqlx-cli --no-default-features --features rustls,postgres
  ```

- An HTTP email service compatible with the application's Postmark-style `/email` endpoint for sending real messages

## Local setup

From the project root, start PostgreSQL, create the database, and run migrations:

```sh
./scripts/init_db.sh
```

The script defaults to a PostgreSQL container named `postgres`, database `newsletter`, and an application database user named `app`. It requires Docker and the SQLx CLI. The database name, port, and credentials can be changed with the environment variables documented at the top of the script.

Start Redis in a separate container:

```sh
./scripts/init_redis.sh
```

The script uses port `6379` and exits if it finds a running Redis container.

SQLx's query macros validate SQL at compile time. Set `DATABASE_URL` to a reachable, migrated PostgreSQL database when building or testing. For the default database setup:

```sh
export DATABASE_URL='postgres://app:secret@localhost:5432/newsletter'
```

The web application reads its own database configuration separately. The default local settings use PostgreSQL's `postgres` user; they can be overridden with environment variables. For example, to use the application user created by the script:

```sh
export APP_DATABASE__USERNAME=app
export APP_DATABASE__PASSWORD=secret
```

Configure the email service and the application URL used in confirmation links before exercising email delivery:

```sh
export APP_EMAIL_CLIENT__BASE_URL='https://your-email-service.example'
export APP_EMAIL_CLIENT__SENDER_EMAIL='sender@example.com'
export APP_EMAIL_CLIENT__AUTHORIZATION_TOKEN='your-token'
export APP_APPLICATION__BASE_URL='http://127.0.0.1:8000'
```

Provide actual values for your email service; the defaults in `configuration/base.yaml` are development placeholders. Do not commit real credentials.

Start the application:

```sh
cargo run
```

The server listens at `http://127.0.0.1:8000` by default. The delivery worker is started alongside it in the same process. Check the server with:

```sh
curl http://127.0.0.1:8000/health_check
```

## Main routes

| Route | Purpose |
| --- | --- |
| `GET /health_check` | Health check |
| `POST /subscriptions` | Submit a URL-encoded `name` and `email` subscription form |
| `GET /subscriptions/confirm` | Confirm a subscription using its emailed token |
| `GET`, `POST /login` | Show the login form and authenticate |
| `GET /admin/dashboard` | Authenticated dashboard |
| `GET`, `POST /admin/newsletters` | Show the newsletter form and queue an issue |
| `GET`, `POST /admin/password` | Show and submit the password-change form |
| `POST /admin/logout` | End the session |

Admin routes require a logged-in session. Subscriptions must be confirmed before they are included in the delivery queue.

## Tests

With PostgreSQL and Redis running and `DATABASE_URL` set to a migrated database, run:

```sh
cargo test
```

The API tests create isolated PostgreSQL databases and use a mock email server. The configured database user needs permission to create databases. The tests can process queued emails on demand instead of waiting for the continuously running worker.

To run one API test and display tracing output:

```sh
TEST_LOG=1 cargo test --test api newsletters_are_delivered_to_confirmed_subscribers -- --nocapture
```

After tests have stopped, `bash scripts/cleanup_test_databases.sh` can remove databases matching the test database naming pattern. Review the script and its connection settings before running it.

## Configuration

Configuration is loaded from `configuration/base.yaml`, followed by `configuration/local.yaml` by default. Set `APP_ENVIRONMENT=production` to load `configuration/production.yaml` instead. Environment variables prefixed with `APP_` override settings; nested fields use double underscores, such as `APP_DATABASE__HOST`.

The application requires PostgreSQL and Redis. The email base URL, sender, token, application base URL, and session-signing secret should be configured for the environment where it runs. The checked-in values are for local development, not production credentials.
