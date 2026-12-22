// the homepage view (app/src/home.rs) is deeper than the default 128 allows
#![recursion_limit = "256"]

use app::{App, shell};
use axum::{
    Router,
    extract::DefaultBodyLimit,
    routing::{get, post},
};
use leptos::prelude::*;
use leptos_axum::{LeptosRoutes, generate_route_list};

mod access_log;
mod account;
mod db;
mod documents;
mod files;
mod http;
mod import;
mod jobs;
mod payroll;

/// Database URLs come from the environment only (TRD §15).
fn required_env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set"))
}

#[tokio::main]
#[expect(
    clippy::expect_used,
    reason = "startup stops at once on bad settings, naming what failed"
)]
async fn main() {
    let _tracker = http::init_logs();
    if std::env::args().nth(1).as_deref() == Some("migrate") {
        db::migrate(&required_env("OWNER_DATABASE_URL"))
            .await
            .expect("migrate");
        return;
    }
    let pool = db::connect_app(&required_env("APP_DATABASE_URL"))
        .await
        .expect("connect to the database");
    // built at start so bad storage settings fail fast
    let docs = documents::Docs {
        pool: pool.clone(),
        files: files::Files::from_env().expect("file storage"),
    };
    let (stop, stopped) = tokio::sync::watch::channel(false);
    let jobs = jobs::spawn(pool.clone(), docs.files.clone(), stopped.clone());

    let conf = get_configuration(None).expect("leptos configuration");
    let addr = conf.leptos_options.site_addr;
    let leptos_options = conf.leptos_options;
    let routes = generate_route_list(App);

    // every page sets its own CSP, carrying the nonce Leptos puts on its inline scripts
    let page = |options: LeptosOptions| {
        http::page_csp(&options);
        shell(options)
    };
    let app = Router::new()
        .route(
            "/healthz",
            get({
                let pool = pool.clone();
                move || db::healthz(pool.clone())
            }),
        )
        .route(
            "/api/documents/{id}",
            post({
                let d = docs.clone();
                move |id, headers, form| documents::upload(d.clone(), id, headers, form)
            })
            // room for the largest file and the form around it; `documents::read` holds the line
            .layer(DefaultBodyLimit::max(app::documents::MAX + 64 * 1024)),
        )
        .route(
            "/api/my-documents",
            post({
                let d = docs.clone();
                move |headers, form| documents::propose(d.clone(), headers, form)
            })
            // room for the largest file and the form around it; `documents::read` holds the line
            .layer(DefaultBodyLimit::max(app::documents::MAX + 64 * 1024)),
        )
        .route(
            "/changes/{item}/file",
            get({
                let d = docs.clone();
                move |item, headers| documents::proposed_file(d.clone(), item, headers)
            }),
        )
        .route(
            "/api/import",
            post({
                let pool = pool.clone();
                move |headers, form| import::upload(pool.clone(), headers, form)
            })
            // room for the largest file and the form around it; `import::upload` holds the line
            .layer(DefaultBodyLimit::max(app::import::MAX_BYTES + 64 * 1024)),
        )
        .route(
            "/api/import/{job}",
            post({
                let pool = pool.clone();
                move |job: axum::extract::Path<String>, headers, form| {
                    import::matching(pool.clone(), job.0, headers, form)
                }
            }),
        )
        .route(
            "/api/import/{job}/run",
            post({
                let pool = pool.clone();
                move |job, headers| import::run(pool.clone(), job, headers)
            }),
        )
        .route(
            "/import-template.csv",
            get({
                let pool = pool.clone();
                move |headers| import::template(pool.clone(), headers)
            }),
        )
        .route(
            "/access-log.csv",
            get({
                let pool = pool.clone();
                move |q, headers| access_log::export(pool.clone(), q, headers)
            }),
        )
        .route(
            "/payroll.csv",
            get({
                let pool = pool.clone();
                move |q, headers| payroll::export(pool.clone(), q, headers)
            }),
        )
        .route(
            "/payroll/exports.csv",
            get({
                let pool = pool.clone();
                move |q, headers| payroll::download(pool.clone(), q, headers)
            }),
        )
        .route(
            "/me/data.zip",
            get({
                let d = docs.clone();
                move |headers| account::download(d.clone(), headers)
            }),
        )
        .route(
            "/people/{id}/data.zip",
            get({
                let d = docs.clone();
                move |id, headers| account::download_archived(d.clone(), id, headers)
            }),
        )
        .route(
            "/documents/{id}",
            get(move |id, headers| documents::download(docs.clone(), id, headers)),
        )
        // pages and server functions get the pool from context
        .leptos_routes_with_context(
            &leptos_options,
            routes,
            move || provide_context(pool.clone()),
            {
                let leptos_options = leptos_options.clone();
                move || page(leptos_options.clone())
            },
        )
        .fallback(leptos_axum::file_and_error_handler(page))
        .with_state(leptos_options);
    let app = http::layers(app);

    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .expect("bind site-addr");
    tracing::info!("listening on http://{addr}");
    let mut server = tokio::spawn(http::serve(listener, app, stopped));
    tokio::select! {
        () = http::stop_signal() => {}
        ended = &mut server => ended.expect("server task").expect("server"),
    }
    tracing::info!("stopping: finishing requests in flight and the job round");
    _ = stop.send(true);
    let finish = async {
        _ = server.await;
        _ = jobs.await;
    };
    if tokio::time::timeout(http::GRACE, finish).await.is_err() {
        tracing::warn!("stopped after {:?} with work still running", http::GRACE);
    }
}
