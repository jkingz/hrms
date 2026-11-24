// the homepage view (app/src/home.rs) is deeper than the default 128 allows
#![recursion_limit = "256"]

use app::{App, shell};
use axum::{Router, routing::get};
use leptos::prelude::*;
use leptos_axum::{LeptosRoutes, generate_route_list};

mod db;
mod files;
mod http;
mod jobs;

/// Database URLs come from the environment only (TRD §15).
fn required_env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set"))
}

#[tokio::main]
async fn main() {
    http::init_logs();
    if std::env::args().nth(1).as_deref() == Some("migrate") {
        db::migrate(&required_env("OWNER_DATABASE_URL"))
            .await
            .expect("migrate");
        return;
    }
    let pool = db::connect_app(&required_env("APP_DATABASE_URL"))
        .await
        .expect("connect to the database");
    // built at start so bad storage settings fail fast; handed to Documents in M3
    let _files = files::Files::from_env().expect("file storage");
    jobs::spawn(pool.clone());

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
    // the peer address feeds login throttling (auth::client_ip)
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .await
    .expect("server");
}
