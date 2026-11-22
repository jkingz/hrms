//! Request logging (TRD §14) and security headers (TRD §13) for every response.

use axum::{
    Router,
    body::Body,
    http::{HeaderName, HeaderValue, Request, StatusCode, header},
    middleware::{Next, from_fn},
    response::{IntoResponse, Response},
};
use leptos::{config::Env, prelude::*};
use tower_http::{
    request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer},
    set_header::SetResponseHeaderLayer,
    trace::{DefaultOnResponse, TraceLayer},
};
use tracing::{Level, field::Empty};

const REQUEST_ID: HeaderName = HeaderName::from_static("x-request-id");

/// For responses that aren't pages (health check, files, server functions): nothing may run.
const STRICT_CSP: &str =
    "default-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'";

/// One JSON object per line on stdout.
pub fn init_logs() {
    tracing_subscriber::fmt()
        .json()
        .with_max_level(Level::INFO)
        .init();
}

/// Called while rendering a page: allows only the inline scripts carrying this response's nonce
/// (Leptos adds it to its hydration and streaming scripts).
pub fn page_csp(options: &LeptosOptions) {
    let Some(nonce) = leptos::nonce::use_nonce() else {
        return;
    };
    // `cargo leptos watch` reloads the page over a websocket on another port
    let dev = if options.env == Env::DEV { " ws:" } else { "" };
    let csp = format!(
        "default-src 'self'; script-src 'self' 'nonce-{nonce}' 'wasm-unsafe-eval'; \
         connect-src 'self'{dev}; object-src 'none'; base-uri 'none'; form-action 'self'; \
         frame-ancestors 'none'"
    );
    expect_context::<leptos_axum::ResponseOptions>().insert_header(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_str(&csp).expect("ascii"),
    );
}

/// Refuses a server-function call made from another site (TRD §3). Browsers send `Origin`
/// on every POST, so a call without one is refused too.
async fn same_origin(req: Request<Body>, next: Next) -> Response {
    if req.uri().path().starts_with("/api/") {
        let h = req.headers();
        let host = h.get(header::HOST).and_then(|v| v.to_str().ok());
        let origin = h
            .get(header::ORIGIN)
            .and_then(|v| v.to_str().ok())
            .and_then(|o| o.split_once("://"))
            .map(|(_, rest)| rest);
        if host.is_none() || host != origin {
            return StatusCode::FORBIDDEN.into_response();
        }
    }
    next.run(req).await
}

/// Wraps every route. The request span holds ids only: never the query string, headers or
/// body, which can carry names, emails or Sensitive values.
pub fn layers<S: Clone + Send + Sync + 'static>(router: Router<S>) -> Router<S> {
    let headers = [
        (
            header::STRICT_TRANSPORT_SECURITY,
            "max-age=63072000; includeSubDomains",
        ),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "same-origin"),
    ];
    let trace = TraceLayer::new_for_http()
        .make_span_with(|req: &Request<_>| {
            let id = req
                .headers()
                .get(REQUEST_ID)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            // user_id and company_id are recorded by the session code once sign-in exists
            tracing::info_span!("request", request_id = id, method = %req.method(),
                path = req.uri().path(), user_id = Empty, company_id = Empty)
        })
        .on_request(())
        .on_failure(()) // the response line already carries the 5xx status
        .on_response(DefaultOnResponse::new().level(Level::INFO));

    // axum applies the last `.layer` first, so this reads from innermost to outermost
    let router = headers.into_iter().fold(router, |r, (name, value)| {
        r.layer(SetResponseHeaderLayer::overriding(
            name,
            HeaderValue::from_static(value),
        ))
    });
    router
        .layer(from_fn(same_origin))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(STRICT_CSP),
        ))
        .layer(PropagateRequestIdLayer::new(REQUEST_ID))
        .layer(trace)
        .layer(SetRequestIdLayer::new(REQUEST_ID, MakeRequestUuid))
}

/// Captures this thread's JSON log lines, for tests that check what reaches the logs.
#[cfg(test)]
pub mod test_logs {
    use std::{
        io::Write,
        sync::{Arc, Mutex},
    };

    #[derive(Clone, Default)]
    pub struct Logs(Arc<Mutex<Vec<u8>>>);
    impl Logs {
        pub fn text(&self) -> String {
            String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
        }
    }
    impl Write for Logs {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// Logs go to the returned buffer until the guard drops (current-thread runtime only).
    pub fn capture() -> (Logs, tracing::subscriber::DefaultGuard) {
        let logs = Logs::default();
        let writer = logs.clone();
        let guard = tracing::subscriber::set_default(
            tracing_subscriber::fmt()
                .json()
                .with_max_level(tracing::Level::INFO)
                .with_writer(move || writer.clone())
                .finish(),
        );
        (logs, guard)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Body, routing::get};
    use tower::ServiceExt;

    #[tokio::test]
    async fn one_json_line_per_request_without_personal_values() {
        let (buf, _guard) = test_logs::capture();

        let app = layers(Router::new().route("/employees", get(|| async { "ok" })));
        let res = app
            .oneshot(
                Request::get("/employees?email=ana%40example.com&name=Ana")
                    .header(header::COOKIE, "session=secret-token")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        let h = res.headers();
        assert_eq!(h[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert_eq!(h[header::REFERRER_POLICY], "same-origin");
        assert!(
            h[header::STRICT_TRANSPORT_SECURITY]
                .to_str()
                .unwrap()
                .starts_with("max-age=")
        );
        assert!(
            h[header::CONTENT_SECURITY_POLICY]
                .to_str()
                .unwrap()
                .contains("frame-ancestors 'none'")
        );
        let id = h[REQUEST_ID].to_str().unwrap().to_owned();

        let logs = buf.text();
        let lines: Vec<_> = logs.lines().collect();
        assert_eq!(lines.len(), 1, "{logs}");
        assert!(
            lines[0].contains(&format!(r#""request_id":"{id}""#)),
            "{logs}"
        );
        assert!(lines[0].contains(r#""path":"/employees""#), "{logs}");
        for secret in ["example.com", "name=", "secret-token"] {
            assert!(!logs.contains(secret), "{secret} leaked: {logs}");
        }
    }

    #[tokio::test]
    async fn server_functions_refuse_another_origin() {
        let app = layers(Router::new().route("/api/x", axum::routing::post(|| async { "ok" })));
        let call = |origin: Option<&str>| {
            let mut req = Request::post("/api/x").header(header::HOST, "hrms.test");
            if let Some(o) = origin {
                req = req.header(header::ORIGIN, o);
            }
            app.clone().oneshot(req.body(Body::empty()).unwrap())
        };
        assert_eq!(call(Some("https://hrms.test")).await.unwrap().status(), 200);
        assert_eq!(call(Some("https://evil.test")).await.unwrap().status(), 403);
        assert_eq!(
            call(Some("https://hrms.test.evil.test"))
                .await
                .unwrap()
                .status(),
            403
        );
        assert_eq!(call(None).await.unwrap().status(), 403);
    }
}
