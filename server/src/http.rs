//! Request logging (TRD §14) and security headers (TRD §13) for every response.

use axum::{
    Router,
    body::Body,
    extract::ConnectInfo,
    http::{HeaderName, HeaderValue, Request, StatusCode, header},
    middleware::{Next, from_fn},
    response::{IntoResponse, Response},
};
use leptos::{config::Env, prelude::*};
use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};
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
#[expect(clippy::expect_used, reason = "the policy is ASCII")]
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

/// Counts requests per address in fixed windows.
// shortcut: in memory, so a restart resets it and each instance counts alone; move to Postgres or the proxy when staging runs more than one.
struct Limit {
    max: u32,
    per: Duration,
    /// Addresses counted apart in one window; past it, new ones share a count, so a flood of
    /// distinct addresses can't grow memory without end (#218).
    addresses: usize,
    seen: Mutex<(Instant, HashMap<IpAddr, u32>)>,
}

impl Limit {
    fn new(max: u32, per: Duration) -> Self {
        Self {
            max,
            per,
            addresses: 10_000,
            seen: Mutex::new((Instant::now(), HashMap::new())),
        }
    }

    /// True while `ip` is within its limit for the window `now` falls in.
    fn allows(&self, ip: IpAddr, now: Instant) -> bool {
        let mut seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
        if now.duration_since(seen.0) >= self.per {
            *seen = (now, HashMap::new()); // a new window forgets every address
        }
        let ip = if seen.1.len() >= self.addresses && !seen.1.contains_key(&ip) {
            IpAddr::from([0, 0, 0, 0])
        } else {
            ip
        };
        let n = seen.1.entry(ip).or_default();
        *n += 1;
        *n <= self.max
    }
}

/// Rate limits on server functions (TRD §3), per address: sign-in (and accepting an invite) and sign-up 100 an hour each,
/// anything else 600 a minute (high, as a whole office can share one address).
async fn rate_limit(req: Request<Body>, next: Next) -> Response {
    static SIGN_IN: LazyLock<Limit> = LazyLock::new(|| Limit::new(100, Duration::from_secs(3600)));
    static SIGN_UP: LazyLock<Limit> = LazyLock::new(|| Limit::new(100, Duration::from_secs(3600)));
    static ANY: LazyLock<Limit> = LazyLock::new(|| Limit::new(600, Duration::from_secs(60)));
    let path = req.uri().path();
    if path.starts_with("/api/") {
        let peer = req
            .extensions()
            .get::<ConnectInfo<SocketAddr>>()
            .map_or(IpAddr::from([0, 0, 0, 0]), |c| c.0.ip());
        let ip = app::auth::client_ip(req.headers(), peer);
        let now = Instant::now();
        // a local connection with nothing forwarded is development or the end-to-end tests, which
        // sign up a Company per test; a forwarded address is never trusted to skip the limits
        let local = peer.is_loopback() && !req.headers().contains_key("x-forwarded-for");
        let ok = local
            || ANY.allows(ip, now)
                && (!(path.starts_with("/api/sign_in") || path.starts_with("/api/accept_invite"))
                    || SIGN_IN.allows(ip, now))
                && (!path.starts_with("/api/sign_up") || SIGN_UP.allows(ip, now));
        if !ok {
            return (
                StatusCode::TOO_MANY_REQUESTS,
                "Too many requests. Try again later.",
            )
                .into_response();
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
        .layer(from_fn(rate_limit))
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

    #[test]
    fn a_limit_counts_per_address_and_resets_each_window() {
        let limit = Limit::new(2, Duration::from_secs(60));
        let (a, b): (IpAddr, IpAddr) = (
            "203.0.113.7".parse().unwrap(),
            "198.51.100.1".parse().unwrap(),
        );
        let t = Instant::now();
        assert!(limit.allows(a, t) && limit.allows(a, t));
        assert!(!limit.allows(a, t), "3rd in the window");
        assert!(limit.allows(b, t), "another address has its own count");
        assert!(limit.allows(a, t + Duration::from_secs(60)), "a new window");
    }

    #[tokio::test]
    async fn sign_in_and_sign_up_allow_100_an_hour_per_address_but_not_from_loopback() {
        let ok = || async { "ok" };
        let app = layers(
            Router::new()
                .route("/api/sign_in", axum::routing::post(ok))
                .route("/api/sign_up", axum::routing::post(ok))
                .route("/api/accept_invite", axum::routing::post(ok)),
        );
        let call = |path: &'static str, from: &'static str| {
            let req = Request::post(path)
                .header(header::HOST, "hrms.test")
                .header(header::ORIGIN, "https://hrms.test")
                .header("x-forwarded-for", from);
            app.clone().oneshot(req.body(Body::empty()).unwrap())
        };
        // accepting an invite shares sign-in's count, so it gets an address of its own here
        for (path, ip, forged) in [
            ("/api/sign_in", "203.0.113.7", "127.0.0.1"),
            ("/api/sign_up", "203.0.113.7", "127.0.0.1"),
            ("/api/accept_invite", "203.0.113.9", "127.0.0.2"),
        ] {
            for _ in 0..100 {
                assert_eq!(call(path, ip).await.unwrap().status(), 200);
            }
            assert_eq!(call(path, ip).await.unwrap().status(), 429, "{path}");
            assert_eq!(call(path, "198.51.100.1").await.unwrap().status(), 200);
            // a forwarded loopback address is a forgery, counted like any other (#218)
            for _ in 0..100 {
                assert_eq!(call(path, forged).await.unwrap().status(), 200);
            }
            assert_eq!(call(path, forged).await.unwrap().status(), 429, "{path}");
        }
        // a local connection with nothing forwarded is development or the end-to-end tests
        for _ in 0..101 {
            let req = Request::post("/api/sign_up")
                .header(header::HOST, "hrms.test")
                .header(header::ORIGIN, "https://hrms.test")
                .extension(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 3000))));
            let res = app.clone().oneshot(req.body(Body::empty()).unwrap());
            assert_eq!(res.await.unwrap().status(), 200);
        }
    }

    #[test]
    fn a_limit_holds_a_bounded_number_of_addresses() {
        let mut limit = Limit::new(1, Duration::from_secs(60));
        limit.addresses = 2;
        let ip = |n: u8| IpAddr::from([198, 51, 100, n]);
        let t = Instant::now();
        assert!(limit.allows(ip(1), t) && limit.allows(ip(2), t));
        // once full, new addresses share one count, so memory stays bounded
        assert!(limit.allows(ip(3), t));
        assert!(!limit.allows(ip(4), t));
        assert!(
            !limit.allows(ip(1), t),
            "known addresses keep their own count"
        );
        assert_eq!(limit.seen.lock().unwrap().1.len(), 3);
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
