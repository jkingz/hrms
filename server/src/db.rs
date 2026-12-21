//! Database roles (TRD §2, §15): migrations run as the owner, the server as `hrms_app`.

use axum::http::StatusCode;
use sqlx::{
    PgExecutor, PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use std::time::Duration;

static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../migrations");

/// `server migrate`: applies pending migrations as the owner role, then exits.
pub async fn migrate(owner_url: &str) -> Result<(), Box<dyn std::error::Error>> {
    let pool = PgPool::connect(owner_url).await?;
    MIGRATOR.run(&pool).await?;
    Ok(())
}

/// Connects as the app role, refusing a role that RLS wouldn't apply to.
/// Pool settings are in TRD §13.
pub async fn connect_app(app_url: &str) -> Result<PgPool, Box<dyn std::error::Error>> {
    let pool = PgPoolOptions::new()
        .max_connections(10)
        .min_connections(0)
        // a health check must answer quickly when the database is gone
        .acquire_timeout(Duration::from_secs(3))
        .idle_timeout(Duration::from_secs(5 * 60))
        .max_lifetime(Duration::from_secs(30 * 60))
        .connect_with(statement_limit(app_url.parse()?))
        .await?;
    if !is_restricted(&pool).await? {
        return Err("APP_DATABASE_URL must use the hrms_app role: this role owns tables or bypasses row-level security".into());
    }
    Ok(pool)
}

/// A statement that runs this long is a bug or a stuck lock: it fails, and its transaction
/// rolls back, instead of holding a connection past the request's own limit.
fn statement_limit(o: PgConnectOptions) -> PgConnectOptions {
    o.options([("statement_timeout", "15s")])
}

/// True when the connected role isn't a superuser, can't bypass RLS, and neither owns
/// a table nor belongs to a role that does.
async fn is_restricted(db: impl PgExecutor<'_>) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "select not (rolsuper or rolbypassrls)
            and not exists (select from pg_tables where schemaname = 'public'
                            and pg_has_role(current_user, tableowner, 'MEMBER'))
         from pg_roles where rolname = current_user",
    )
    .fetch_one(db)
    .await
}

/// `/healthz` (TRD §14): healthy only when the database answers.
pub async fn healthz(pool: PgPool) -> (StatusCode, &'static str) {
    match sqlx::query("select 1").execute(&pool).await {
        Ok(_) => (StatusCode::OK, "ok"),
        Err(e) => {
            tracing::error!("healthz: database unavailable: {e}");
            (StatusCode::SERVICE_UNAVAILABLE, "database unavailable")
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use app::db::in_company;
    use sqlx::PgConnection;

    #[sqlx::test(migrations = false)]
    async fn app_connections_stop_a_statement_after_15_seconds(
        _: PgPoolOptions,
        o: PgConnectOptions,
    ) -> sqlx::Result<()> {
        let pool = PgPoolOptions::new()
            .connect_with(statement_limit(o))
            .await?;
        let limit: String = sqlx::query_scalar("show statement_timeout")
            .fetch_one(&pool)
            .await?;
        assert_eq!(limit, "15s");
        Ok(())
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn only_the_app_role_counts_as_restricted(pool: PgPool) -> sqlx::Result<()> {
        // the test pool connects as the superuser that owns the tables
        assert!(!is_restricted(&pool).await?);

        let mut conn = pool.acquire().await?;
        sqlx::query("set role hrms_app").execute(&mut *conn).await?;
        assert!(is_restricted(&mut *conn).await?);
        Ok(())
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn healthz_follows_the_database(pool: PgPool) {
        assert_eq!(healthz(pool.clone()).await.0, StatusCode::OK);
        pool.close().await;
        assert_eq!(healthz(pool).await.0, StatusCode::SERVICE_UNAVAILABLE);
    }

    /// A pool that connects as `hrms_app`, so row-level security applies. With one
    /// connection, every call reuses it.
    pub async fn app_pool(owner: &PgPool, connections: u32) -> PgPool {
        PgPoolOptions::new()
            .max_connections(connections)
            .after_connect(|c, _| {
                Box::pin(async move {
                    sqlx::query("set role hrms_app")
                        .execute(c)
                        .await
                        .map(|_| ())
                })
            })
            .connect_with((*owner.connect_options()).clone())
            .await
            .unwrap()
    }

    const A: &str = "00000000-0000-0000-0000-00000000000a";
    const B: &str = "00000000-0000-0000-0000-00000000000b";

    pub async fn add_employee(c: &mut PgConnection, company: &str, name: &str) -> sqlx::Result<()> {
        sqlx::query("insert into employee (company_id, first_name, last_name, work_email, start_date) values ($1::uuid, $2, 'X', $2 || '@x.test', '2026-01-05')")
            .bind(company).bind(name).execute(c).await.map(|_| ())
    }

    async fn names(pool: &PgPool, company: &str) -> Vec<String> {
        in_company(pool, company, async |c| {
            sqlx::query_scalar::<_, String>("select first_name from employee order by 1")
                .fetch_all(c)
                .await
        })
        .await
        .unwrap()
    }

    /// Two Companies, each with one Employee, created through the helper.
    async fn two_companies(pool: &PgPool) {
        for (id, name) in [(A, "Ana"), (B, "Bo")] {
            in_company(pool, id, async |c| {
                sqlx::query("insert into company (id, name) values ($1::uuid, $1)")
                    .bind(id)
                    .execute(&mut *c)
                    .await?;
                add_employee(c, id, name).await
            })
            .await
            .unwrap();
        }
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn each_company_sees_only_its_own_rows(owner: PgPool) {
        let pool = app_pool(&owner, 1).await;
        two_companies(&pool).await;
        assert_eq!(names(&pool, A).await, ["Ana"]);
        assert_eq!(names(&pool, B).await, ["Bo"]);
        // a write naming the other Company is refused by row-level security
        let err = in_company(&pool, A, async |c| add_employee(c, B, "Eve").await).await;
        assert!(err.is_err());
        assert_eq!(names(&pool, B).await, ["Bo"]);
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn no_company_set_sees_nothing(owner: PgPool) {
        let pool = app_pool(&owner, 1).await;
        two_companies(&pool).await;
        let n: i64 = sqlx::query_scalar("select count(*) from employee")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(n, 0);
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn an_error_rolls_back_every_write(owner: PgPool) {
        let pool = app_pool(&owner, 1).await;
        two_companies(&pool).await;
        let r: Result<(), sqlx::Error> = in_company(&pool, A, async |c| {
            add_employee(&mut *c, A, "Cy").await?;
            sqlx::query("select 1/0").execute(c).await?; // fails after the first write
            Ok(())
        })
        .await;
        assert!(r.is_err());
        assert_eq!(names(&pool, A).await, ["Ana"]);
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn the_company_never_leaks_to_the_next_request(owner: PgPool) {
        let pool = app_pool(&owner, 1).await; // one connection, so the next query reuses it
        let setting = async || {
            sqlx::query_scalar::<_, Option<String>>(
                "select nullif(current_setting('app.company_id', true), '')",
            )
            .fetch_one(&pool)
            .await
            .unwrap()
        };
        in_company(&pool, A, async |_| Ok::<_, sqlx::Error>(()))
            .await
            .unwrap();
        assert_eq!(setting().await, None);
        let _ = in_company(&pool, A, async |_| Err::<(), _>(sqlx::Error::RowNotFound)).await;
        assert_eq!(setting().await, None);
    }

    fn form(email: &str, password: &str) -> app::auth::SignUp {
        app::auth::SignUp {
            first_name: "Jordan".into(),
            last_name: "Lee".into(),
            email: email.into(),
            password: password.into(),
            company_name: "Brightwell Co.".into(),
            time_zone: None,
        }
    }

    /// Rows per table, read as the owner so RLS doesn't hide them.
    async fn counts(owner: &PgPool) -> (i64, i64, i64, i64) {
        sqlx::query_as(
            "select (select count(*) from company), (select count(*) from employee),
                    (select count(*) from app_user where role = 'hr_admin'), (select count(*) from session)",
        )
        .fetch_one(owner)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn sign_up_creates_one_of_each_and_stores_only_the_token_hash(owner: PgPool) {
        use app::auth::{COOKIE, session, sign_up, token_hash};
        let pool = app_pool(&owner, 2).await;
        let cookie = sign_up(&pool, form("jordan@brightwell.test", "harbour-lamp-41"))
            .await
            .unwrap();
        assert_eq!(counts(&owner).await, (1, 1, 1, 1));

        let token = cookie
            .strip_prefix(&format!("{COOKIE}="))
            .unwrap()
            .split(';')
            .next()
            .unwrap();
        assert_eq!(token.len(), 64, "32 bytes, hex");
        for attr in ["Path=/", "HttpOnly", "Secure", "SameSite=Lax"] {
            assert!(cookie.contains(attr), "{cookie}");
        }
        let stored: Vec<u8> = sqlx::query_scalar("select token_hash from session")
            .fetch_one(&owner)
            .await
            .unwrap();
        assert_eq!(stored, token_hash(token));
        assert_ne!(stored, token.as_bytes());
        let hash: String = sqlx::query_scalar("select password_hash from app_user")
            .fetch_one(&owner)
            .await
            .unwrap();
        assert!(hash.starts_with("$argon2id$"));

        // the session resolves to the new Company; anything else to nothing
        let company: String = sqlx::query_scalar("select id::text from company")
            .fetch_one(&owner)
            .await
            .unwrap();
        let header = format!("theme=dark; {COOKIE}={token}");
        assert_eq!(
            session(&pool, Some(&header)).await.unwrap().map(|(c, _)| c),
            Some(company)
        );
        assert_eq!(
            session(&pool, Some(&format!("{COOKIE}=00"))).await.unwrap(),
            None
        );
        assert_eq!(session(&pool, None).await.unwrap(), None);
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn a_failed_sign_up_leaves_nothing_behind(owner: PgPool) {
        use app::auth::{SignUpError, sign_up};
        let pool = app_pool(&owner, 2).await;
        sign_up(&pool, form("jordan@brightwell.test", "harbour-lamp-41"))
            .await
            .unwrap();
        // the User insert fails after the Company and Employee went in: all of it rolls back
        let again = sign_up(&pool, form("JORDAN@brightwell.test", "harbour-lamp-41")).await;
        assert_eq!(again, Err(SignUpError::Taken));
        assert!(matches!(
            sign_up(&pool, form("sam@brightwell.test", "short")).await,
            Err(SignUpError::Invalid(_))
        ));
        assert_eq!(counts(&owner).await, (1, 1, 1, 1));
    }

    /// Signs up Jordan and returns the session's token.
    async fn signed_up(pool: &PgPool) -> String {
        let cookie = app::auth::sign_up(pool, form("jordan@brightwell.test", "harbour-lamp-41"))
            .await
            .unwrap();
        token(&cookie)
    }

    fn token(cookie: &str) -> String {
        cookie
            .split(';')
            .next()
            .unwrap()
            .split_once('=')
            .unwrap()
            .1
            .to_owned()
    }

    fn header(token: &str) -> String {
        format!("{}={token}", app::auth::COOKIE)
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn sign_in_needs_the_right_password_and_an_enabled_user(owner: PgPool) {
        use app::auth::{session, sign_in};
        let pool = app_pool(&owner, 2).await;
        signed_up(&pool).await;

        let cookie = sign_in(
            &pool,
            "Jordan@Brightwell.test",
            "harbour-lamp-41".into(),
            HOME,
        )
        .await
        .unwrap();
        let fresh = token(&cookie.expect("signed in"));
        assert!(
            session(&pool, Some(&header(&fresh)))
                .await
                .unwrap()
                .is_some()
        );

        // a wrong password and an unknown email look the same to the caller
        assert_eq!(
            sign_in(
                &pool,
                "jordan@brightwell.test",
                "harbour-lamp-42".into(),
                HOME
            )
            .await
            .unwrap(),
            None
        );
        assert_eq!(
            sign_in(
                &pool,
                "nobody@brightwell.test",
                "harbour-lamp-41".into(),
                HOME
            )
            .await
            .unwrap(),
            None
        );

        sqlx::query("update app_user set disabled_at = now()")
            .execute(&owner)
            .await
            .unwrap();
        assert_eq!(
            sign_in(
                &pool,
                "jordan@brightwell.test",
                "harbour-lamp-41".into(),
                HOME
            )
            .await
            .unwrap(),
            None
        );
        // and the sessions it already had stop working
        assert_eq!(session(&pool, Some(&header(&fresh))).await.unwrap(), None);
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn sign_out_deletes_the_session_and_clears_the_cookie(owner: PgPool) {
        use app::auth::{session, sign_out};
        let pool = app_pool(&owner, 2).await;
        let t = signed_up(&pool).await;

        let cleared = sign_out(&pool, Some(&header(&t))).await.unwrap();
        assert!(
            cleared.starts_with(&format!("{}=;", app::auth::COOKIE))
                && cleared.contains("Max-Age=0"),
            "{cleared}"
        );
        let left: i64 = sqlx::query_scalar("select count(*) from session")
            .fetch_one(&owner)
            .await
            .unwrap();
        assert_eq!(left, 0);
        assert_eq!(session(&pool, Some(&header(&t))).await.unwrap(), None);
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn sessions_end_after_8_hours_idle_or_14_days(owner: PgPool) {
        use app::auth::session;
        let pool = app_pool(&owner, 2).await;
        let t = signed_up(&pool).await;
        let live = async || session(&pool, Some(&header(&t))).await.unwrap().is_some();
        assert!(live().await);

        // used 7 hours ago: still live, and using it moves the idle limit to 8 hours from now
        sqlx::query("update session set expires_at = now() + interval '1 hour'")
            .execute(&owner)
            .await
            .unwrap();
        assert!(live().await);
        let left: f64 = sqlx::query_scalar(
            "select extract(epoch from expires_at - now())::float8 from session",
        )
        .fetch_one(&owner)
        .await
        .unwrap();
        assert!(left > 7.9 * 3600.0, "{left}");

        // idle for 8 hours
        sqlx::query("update session set expires_at = now() - interval '1 second'")
            .execute(&owner)
            .await
            .unwrap();
        assert!(!live().await);

        // in use, but started more than 14 days ago
        sqlx::query("update session set created_at = now() - interval '14 days 1 minute', expires_at = now() + interval '1 hour'")
            .execute(&owner).await.unwrap();
        assert!(!live().await);
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn session_left_counts_down_without_extending_the_session(owner: PgPool) {
        use app::auth::session_left;
        let pool = app_pool(&owner, 2).await;
        let t = signed_up(&pool).await;
        sqlx::query("update session set expires_at = now() + interval '90 seconds'")
            .execute(&owner)
            .await
            .unwrap();
        let left = session_left(&pool, Some(&header(&t)))
            .await
            .unwrap()
            .unwrap();
        assert!((88..=90).contains(&left), "{left}");
        // asking again didn't move the expiry
        let again = session_left(&pool, Some(&header(&t)))
            .await
            .unwrap()
            .unwrap();
        assert!(again <= left, "{again} > {left}");

        assert_eq!(session_left(&pool, None).await.unwrap(), None);
        sqlx::query("update session set expires_at = now() - interval '1 second'")
            .execute(&owner)
            .await
            .unwrap();
        assert_eq!(session_left(&pool, Some(&header(&t))).await.unwrap(), None);
    }

    const HOME: std::net::IpAddr = std::net::IpAddr::V4(std::net::Ipv4Addr::new(203, 0, 113, 7));

    /// Signs in as Jordan from `ip`; true when it gave a session.
    async fn try_sign_in(pool: &PgPool, password: &str, ip: std::net::IpAddr) -> bool {
        app::auth::sign_in(pool, "jordan@brightwell.test", password.into(), ip)
            .await
            .unwrap()
            .is_some()
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn after_5_failures_for_an_email_from_an_address_it_is_refused_there(owner: PgPool) {
        let pool = app_pool(&owner, 2).await;
        signed_up(&pool).await;
        for _ in 0..4 {
            assert!(!try_sign_in(&pool, "harbour-lamp-42", HOME).await);
        }
        assert!(
            try_sign_in(&pool, "harbour-lamp-41", HOME).await,
            "4 failures: not yet"
        );
        assert!(!try_sign_in(&pool, "harbour-lamp-42", HOME).await);
        // the 6th attempt: refused like a wrong password, even the right one
        assert!(!try_sign_in(&pool, "harbour-lamp-41", HOME).await);
        // a stranger's guesses don't lock the owner out at their own address (#217)
        let elsewhere = std::net::IpAddr::V4(std::net::Ipv4Addr::new(198, 51, 100, 1));
        assert!(try_sign_in(&pool, "harbour-lamp-41", elsewhere).await);
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn after_100_failures_for_an_email_from_anywhere_it_is_refused(owner: PgPool) {
        let pool = app_pool(&owner, 2).await;
        signed_up(&pool).await;
        for n in 0..100u8 {
            let ip = std::net::IpAddr::V4(std::net::Ipv4Addr::new(198, 51, 100, n));
            assert!(!try_sign_in(&pool, "harbour-lamp-42", ip).await);
        }
        assert!(!try_sign_in(&pool, "harbour-lamp-41", HOME).await);
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn after_20_failures_from_an_address_it_is_refused_for_any_email(owner: PgPool) {
        let pool = app_pool(&owner, 2).await;
        signed_up(&pool).await;
        for n in 0..20 {
            let email = format!("guess-{n}@brightwell.test"); // 1 each, under the email limit
            let r = app::auth::sign_in(&pool, &email, "harbour-lamp-41".into(), HOME).await;
            assert_eq!(r.unwrap(), None);
        }
        assert!(!try_sign_in(&pool, "harbour-lamp-41", HOME).await);
        let elsewhere = std::net::IpAddr::V4(std::net::Ipv4Addr::new(198, 51, 100, 1));
        assert!(try_sign_in(&pool, "harbour-lamp-41", elsewhere).await);
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn guesses_sent_at_once_still_get_only_5_tries(owner: PgPool) {
        let pool = app_pool(&owner, 10).await;
        signed_up(&pool).await;
        let mut guesses = tokio::task::JoinSet::new();
        for n in 0..30 {
            let pool = pool.clone();
            guesses.spawn(async move {
                let guess = format!("wrong-guess-{n:04}");
                try_sign_in(&pool, &guess, HOME).await
            });
        }
        while let Some(r) = guesses.join_next().await {
            assert!(!r.unwrap());
        }
        // each guess that reached the password check left a failure row
        let checked: i64 = sqlx::query_scalar("select count(*) from sign_in_failure")
            .fetch_one(&owner)
            .await
            .unwrap();
        assert!(checked <= 5, "{checked} guesses were checked");
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn the_limit_clears_15_minutes_after_the_last_failure(owner: PgPool) {
        let pool = app_pool(&owner, 2).await;
        signed_up(&pool).await;
        for _ in 0..5 {
            assert!(!try_sign_in(&pool, "harbour-lamp-42", HOME).await);
        }
        let back = async |by: &str| {
            sqlx::query("update sign_in_failure set at = at - $1::interval")
                .bind(by)
                .execute(&owner)
                .await
                .unwrap();
        };
        back("14 minutes").await;
        assert!(
            !try_sign_in(&pool, "harbour-lamp-41", HOME).await,
            "still inside the window"
        );
        back("1 minute 1 second").await;
        assert!(try_sign_in(&pool, "harbour-lamp-41", HOME).await);
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn the_company_step_records_each_changed_field_or_a_confirmation(owner: PgPool) {
        use app::authorize::{Role, actor};
        use app::settings::{save_company, setup};
        let pool = app_pool(&owner, 1).await;
        app::auth::sign_up(&pool, form("jordan@brightwell.test", "harbour-lamp-41"))
            .await
            .unwrap();
        let (company, user): (String, String) =
            sqlx::query_as("select company_id::text, id::text from app_user")
                .fetch_one(&owner)
                .await
                .unwrap();
        let save = async |new: (&str, &str, &str, &str, i32, &str)| {
            let new = (
                new.0.into(),
                new.1.into(),
                new.2.into(),
                new.3.into(),
                new.4,
                new.5.into(),
            );
            in_company(&pool, &company, async |c| {
                assert_eq!(actor(c, &user).await?.role, Role::HrAdmin);
                save_company(c, &user, new).await
            })
            .await
            .unwrap()
        };
        let history = async || -> Vec<(String, Option<String>, Option<String>, String)> {
            sqlx::query_as(
                "select field, old_value, new_value, changed_by_name from field_change
                 where entity = 'company' and employee_id is null and source = 'manual'
                   and entity_id = company_id order by id",
            )
            .fetch_all(&owner)
            .await
            .unwrap()
        };
        let row = |f: &str, old: Option<&str>, new: Option<&str>| {
            (
                f.into(),
                old.map(Into::into),
                new.map(Into::into),
                "Jordan Lee".into(),
            )
        };

        let status = async || {
            in_company(&pool, &company, async |c| setup(c, &user).await)
                .await
                .unwrap()
        };
        let s = status().await;
        assert_eq!((s.4, s.5, s.6, s.7), (None, None, false, false));

        // the defaults, accepted as they are
        let defaults = ("Brightwell Co.", "USD", "YYYY-MM-DD", "1,234.56", 72, "UTC");
        assert_eq!(save(defaults).await, Ok(()));
        assert_eq!(history().await, [row("confirmed", None, None)]);

        assert_eq!(
            save((
                " Brightwell Ltd ",
                "EUR",
                "YYYY-MM-DD",
                "1,234.56",
                84,
                "Pacific/Auckland"
            ))
            .await,
            Ok(())
        );
        assert_eq!(
            history().await[1..],
            [
                row("name", Some("Brightwell Co."), Some("Brightwell Ltd")),
                row("currency", Some("USD"), Some("EUR")),
                row("retention_months", Some("72"), Some("84")),
                row("time_zone", Some("UTC"), Some("Pacific/Auckland")),
            ]
        );

        // a field that doesn't validate is named, and nothing is written
        for (bad, field) in [
            (("  ", "EUR", "YYYY-MM-DD", "1,234.56", 84, "UTC"), "name"),
            (
                ("B", "XYZ", "YYYY-MM-DD", "1,234.56", 84, "UTC"),
                "currency",
            ),
            (
                ("B", "EUR", "DD.MM.YYYY", "1,234.56", 84, "UTC"),
                "date_format",
            ),
            (
                ("B", "EUR", "YYYY-MM-DD", "1234", 84, "UTC"),
                "number_format",
            ),
            (
                ("B", "EUR", "YYYY-MM-DD", "1,234.56", 601, "UTC"),
                "retention_months",
            ),
            (
                ("B", "EUR", "YYYY-MM-DD", "1,234.56", -1, "UTC"),
                "retention_months",
            ),
            (
                ("B", "EUR", "YYYY-MM-DD", "1,234.56", 84, "Mars/Olympus"),
                "time_zone",
            ),
        ] {
            assert_eq!(save(bad).await, Err(field));
        }
        assert_eq!(history().await.len(), 5);
        let name: String = sqlx::query_scalar("select name from company")
            .fetch_one(&owner)
            .await
            .unwrap();
        assert_eq!(name, "Brightwell Ltd");

        // S3's statuses come from the data: the step's saver, an active Leave type, a Holiday this year
        let s = status().await;
        assert_eq!(
            (s.0.as_str(), s.1.as_str(), s.3),
            ("Brightwell Ltd", "EUR", 84)
        );
        assert_eq!(s.4.as_deref(), Some("You"));
        assert!(s.5.is_some() && !s.6 && !s.7);
        for q in [
            "insert into leave_type (company_id, name, archived_at) values ($1::uuid, 'Old', now())",
            "insert into holiday (company_id, day, name) values ($1::uuid, current_date - 400, 'Last year')",
        ] {
            sqlx::query(q).bind(&company).execute(&owner).await.unwrap();
        }
        let s = status().await;
        assert!(!s.6 && !s.7, "archived types and past years don't count");
        for q in [
            "insert into leave_type (company_id, name) values ($1::uuid, 'Annual')",
            "insert into holiday (company_id, day, name) values ($1::uuid, current_date, 'Today')",
        ] {
            sqlx::query(q).bind(&company).execute(&owner).await.unwrap();
        }
        let s = status().await;
        assert!(s.6 && s.7);
    }

    #[test]
    fn days_a_year_is_empty_or_a_number_up_to_366() {
        use app::settings::days;
        assert_eq!(days(" "), Ok(None));
        assert_eq!(days("020"), Ok(Some("20".into())));
        assert_eq!(days("12.50"), Ok(Some("12.5".into())));
        assert_eq!(days("366"), Ok(Some("366".into())));
        assert_eq!(days("0"), Ok(Some("0".into())));
        for bad in [
            "366.5", "367", "1000", "-1", "1.234", ".5", "1e2", "ten", "1,5",
        ] {
            assert_eq!(days(bad), Err("yearly_allowance"), "{bad}");
        }
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn the_leave_step_records_each_add_change_and_archive(owner: PgPool) {
        use app::LeaveTypeRow;
        use app::settings::{leave_types, save_leave_types, setup};
        let pool = app_pool(&owner, 1).await;
        app::auth::sign_up(&pool, form("jordan@brightwell.test", "harbour-lamp-41"))
            .await
            .unwrap();
        let (company, user): (String, String) =
            sqlx::query_as("select company_id::text, id::text from app_user")
                .fetch_one(&owner)
                .await
                .unwrap();
        let row = |id: &str, name: &str, days: &str, carry: bool, unpaid: bool| LeaveTypeRow {
            id: id.into(),
            name: name.into(),
            paid: Some("on".into()),
            yearly_allowance: days.into(),
            carry_over: carry.then(|| "on".into()),
            overflow_as_unpaid: if unpaid { "unpaid" } else { "block" }.into(),
            archived: None,
        };
        let save = async |rows: Vec<LeaveTypeRow>| {
            in_company(&pool, &company, async |c| {
                save_leave_types(c, &user, &rows).await
            })
            .await
            .unwrap()
        };
        let types = async || {
            in_company(&pool, &company, async |c| leave_types(c).await)
                .await
                .unwrap()
        };
        let history = async || -> Vec<(String, Option<String>, Option<String>)> {
            sqlx::query_as(
                "select field, old_value, new_value from field_change
                 where entity = 'leave_type' and employee_id is null and source = 'manual'
                   and changed_by_name = 'Jordan Lee' order by id",
            )
            .fetch_all(&owner)
            .await
            .unwrap()
        };
        let h = |f: &str, old: Option<&str>, new: Option<&str>| {
            (f.into(), old.map(Into::into), new.map(Into::into))
        };

        // added: every field is recorded; an untracked type can't carry over or overflow
        assert_eq!(
            save(vec![
                row("", " Annual ", "20.0", true, false),
                row("", "Sick", "", true, true),
            ])
            .await,
            Ok(())
        );
        let t = types().await;
        assert_eq!(
            t.iter()
                .map(|t| (t.1.as_str(), t.3.as_deref(), t.4, t.5))
                .collect::<Vec<_>>(),
            [
                ("Annual", Some("20"), true, false),
                ("Sick", None, false, false)
            ]
        );
        assert_eq!(history().await.len(), 10);
        assert_eq!(history().await[2], h("yearly_allowance", None, Some("20")));
        let s = in_company(&pool, &company, async |c| setup(c, &user).await)
            .await
            .unwrap();
        assert!(s.6, "an active Leave type marks the step done");

        // changed: only the changed fields; Sick archived; a removed new row is dropped
        let (annual, sick) = (t[0].0.clone(), t[1].0.clone());
        let mut gone = row(&sick, "Sick", "", false, false);
        gone.archived = Some("on".into());
        let mut dropped = row("", "", "", false, false);
        dropped.archived = Some("on".into());
        assert_eq!(
            save(vec![
                row(&annual, "Annual", "25", true, true),
                gone,
                dropped
            ])
            .await,
            Ok(())
        );
        let later = history().await[10..].to_vec();
        assert_eq!(later.len(), 3);
        assert_eq!(later[0].0, "archived_at");
        assert_eq!(
            later[1..],
            [
                h("yearly_allowance", Some("20"), Some("25")),
                h("overflow_as_unpaid", Some("false"), Some("true")),
            ]
        );
        assert_eq!(types().await.len(), 1);

        // refused, nothing written: a blank name, bad days, a name already used (even archived)
        for (rows, problem) in [
            (vec![row(&annual, " ", "25", true, true)], (0, "name")),
            (
                vec![
                    row(&annual, "Annual", "25", true, true),
                    row("", "x", "400", false, false),
                ],
                (1, "yearly_allowance"),
            ),
            (
                vec![
                    row(&annual, "Annual", "25", true, true),
                    row("", "sick", "", false, false),
                ],
                (1, "taken"),
            ),
            (
                vec![
                    row(&annual, "Annual", "25", true, true),
                    row("", "ANNUAL", "", false, false),
                ],
                (1, "taken"),
            ),
        ] {
            assert_eq!(save(rows).await, Err(problem));
        }
        assert_eq!(history().await.len(), 13);
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn the_holidays_step_records_each_add_and_remove(owner: PgPool) {
        use app::settings::{holidays, save_holidays, setup};
        use app::{HolidayRow, holidays_opened};
        let pool = app_pool(&owner, 1).await;
        app::auth::sign_up(&pool, form("jordan@brightwell.test", "harbour-lamp-41"))
            .await
            .unwrap();
        let (company, user): (String, String) =
            sqlx::query_as("select company_id::text, id::text from app_user")
                .fetch_one(&owner)
                .await
                .unwrap();
        // typed in the Company's date format, which sign-up sets to YYYY-MM-DD
        let row = |day: &str, name: &str| HolidayRow {
            day: day.into(),
            name: name.into(),
            removed: None,
        };
        // what a form opened now would send
        let opened = async || {
            in_company(&pool, &company, async |c| {
                let f: String = sqlx::query_scalar("select date_format from company")
                    .fetch_one(&mut *c)
                    .await?;
                Ok::<_, sqlx::Error>(holidays_opened(&f, &holidays(c).await?))
            })
            .await
            .unwrap()
        };
        let save_as = async |opened: String, rows: Vec<HolidayRow>| {
            in_company(&pool, &company, async |c| {
                save_holidays(c, &user, &opened, &rows).await
            })
            .await
            .unwrap()
        };
        let save = async |rows: Vec<HolidayRow>| save_as(opened().await, rows).await;
        let list = async || {
            in_company(&pool, &company, async |c| holidays(c).await)
                .await
                .unwrap()
        };
        let history = async || -> Vec<(String, Option<String>, Option<String>)> {
            sqlx::query_as(
                "select field, old_value, new_value from field_change
                 where entity = 'holiday' and employee_id is null and source = 'manual'
                   and changed_by_name = 'Jordan Lee' order by id",
            )
            .fetch_all(&owner)
            .await
            .unwrap()
        };
        let h = |f: &str, old: Option<&str>, new: Option<&str>| {
            (f.into(), old.map(Into::into), new.map(Into::into))
        };
        let year: String = sqlx::query_scalar("select extract(year from current_date)::text")
            .fetch_one(&owner)
            .await
            .unwrap();
        let xmas = format!("{year}-12-25");

        // added: day and name each; a blank row is skipped; a Holiday this year marks the step done
        assert_eq!(
            save(vec![
                row(&xmas, " Christmas Day "),
                row("", ""),
                row("2020-01-01", "New Year"),
            ])
            .await,
            Ok(())
        );
        let both = vec![
            ("2020-01-01".to_owned(), "New Year".to_owned()),
            (xmas.clone(), "Christmas Day".to_owned()),
        ];
        assert_eq!(list().await, both);
        assert_eq!(history().await.len(), 4);
        assert_eq!(history().await[0], h("day", None, Some(&xmas)));
        let s = in_company(&pool, &company, async |c| setup(c, &user).await)
            .await
            .unwrap();
        assert!(s.7, "a Holiday this year marks the step done");

        // removed: old day and name; the unchanged one writes nothing
        let mut gone = row("2020-01-01", "New Year");
        gone.removed = Some("on".into());
        assert_eq!(save(vec![gone, row(&xmas, "Christmas Day")]).await, Ok(()));
        assert_eq!(
            history().await[4..],
            [
                h("day", Some("2020-01-01"), None),
                h("name", Some("New Year"), None)
            ]
        );

        // refused, nothing written: a second Holiday on the same day, a bad date, a blank name
        for (rows, problem) in [
            (
                vec![row(&xmas, "Christmas Day"), row(&xmas, "Boxing Day")],
                (1, "taken:Christmas Day"),
            ),
            (vec![row("25 Dec 2025", "Christmas Day")], (0, "day")),
            (vec![row(&xmas, " ")], (0, "name")),
        ] {
            assert_eq!(
                save(rows).await,
                Err((Some(problem.0), problem.1.to_owned()))
            );
        }
        assert_eq!(history().await.len(), 6);
        assert_eq!(list().await, both[1..]);

        // refused, nothing written: a tab opened before another tab added New Year, and one
        // opened before the date format changed (its 03/04 would be read the other way round)
        let stale = opened().await;
        assert_eq!(
            save(vec![
                row(&xmas, "Christmas Day"),
                row("2027-01-01", "New Year")
            ])
            .await,
            Ok(())
        );
        let refused = |r: Result<(), (Option<usize>, String)>| matches!(r, Err((None, _)));
        assert!(refused(save_as(stale, vec![row(&xmas, "Christmas")]).await));
        let before_switch = opened().await;
        sqlx::query("update company set date_format = 'DD/MM/YYYY' where id = $1::uuid")
            .bind(&company)
            .execute(&owner)
            .await
            .unwrap();
        let day = format!("25/12/{year}");
        let keep = vec![row(&day, "Christmas"), row("01/01/2027", "New Year")];
        assert!(refused(save_as(before_switch, keep.clone()).await));
        assert_eq!(history().await.len(), 8);
        assert_eq!(
            save(keep).await,
            Ok(()),
            "a form opened after the switch saves"
        );
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn sign_up_keeps_a_known_browser_time_zone_and_falls_back_to_utc(owner: PgPool) {
        let pool = app_pool(&owner, 1).await;
        for (email, sent) in [
            ("a@brightwell.test", Some("Asia/Manila")),
            ("b@brightwell.test", Some("Mars/Olympus")),
            ("c@brightwell.test", None),
        ] {
            let f = app::auth::SignUp {
                time_zone: sent.map(Into::into),
                ..form(email, "harbour-lamp-41")
            };
            app::auth::sign_up(&pool, f).await.unwrap();
        }
        let zones: Vec<String> = sqlx::query_scalar(
            "select c.time_zone from company c join app_user u on u.company_id = c.id
             order by u.email",
        )
        .fetch_all(&owner)
        .await
        .unwrap();
        assert_eq!(zones, ["Asia/Manila", "UTC", "UTC"]);
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn company_history_days_are_the_company_time_zone_days(owner: PgPool) {
        let pool = app_pool(&owner, 1).await;
        app::auth::sign_up(&pool, form("jordan@brightwell.test", "harbour-lamp-41"))
            .await
            .unwrap();
        let company: String = sqlx::query_scalar("select company_id::text from app_user")
            .fetch_one(&owner)
            .await
            .unwrap();
        sqlx::query(
            "insert into field_change (company_id, entity, field, new_value, source, changed_at)
             select id, 'company', 'name', 'Brightwell', 'manual', '2026-11-23 23:30Z'
             from company",
        )
        .execute(&owner)
        .await
        .unwrap();
        let day = async |zone: &str| {
            sqlx::query("update company set time_zone = $1")
                .bind(zone)
                .execute(&owner)
                .await
                .unwrap();
            let got = in_company(&pool, &company, async |c| app::settings::history(c).await)
                .await
                .unwrap();
            got[0].5.clone()
        };
        assert_eq!(day("UTC").await, "2026-11-23");
        assert_eq!(day("Pacific/Auckland").await, "2026-11-24");
        assert_eq!(day("America/Los_Angeles").await, "2026-11-23");
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn company_history_lists_company_level_changes_newest_first_in_its_formats(
        owner: PgPool,
    ) {
        let pool = app_pool(&owner, 1).await;
        app::auth::sign_up(&pool, form("jordan@brightwell.test", "harbour-lamp-41"))
            .await
            .unwrap();
        let (company, user): (String, String) =
            sqlx::query_as("select company_id::text, id::text from app_user")
                .fetch_one(&owner)
                .await
                .unwrap();
        let rows = |id: &str, name: &str| {
            vec![app::ListRow {
                id: id.into(),
                name: name.into(),
                ..Default::default()
            }]
        };
        in_company(&pool, &company, async |c| {
            app::settings::save_named(c, &user, false, &rows("", "Ops")).await
        })
        .await
        .unwrap()
        .unwrap();
        let ops: String = sqlx::query_scalar("select id::text from department")
            .fetch_one(&owner)
            .await
            .unwrap();
        in_company(&pool, &company, async |c| {
            app::settings::save_named(c, &user, false, &rows(&ops, "Operations")).await
        })
        .await
        .unwrap()
        .unwrap();
        // a Holiday by an author since purged, and an Employee-level change, which isn't listed
        sqlx::raw_sql(
            "update company set date_format = 'DD/MM/YYYY';
             insert into field_change (company_id, entity, field, new_value, source, changed_by_name)
             select id, 'holiday', 'day', '2026-12-25', 'manual', 'Sam Former' from company;
             insert into field_change (company_id, employee_id, entity, field, new_value, source)
             select company_id, id, 'employee', 'first_name', 'Jo', 'manual' from employee",
        )
        .execute(&owner)
        .await
        .unwrap();
        let today: String = sqlx::query_scalar("select to_char(now(), 'DD/MM/YYYY')")
            .fetch_one(&owner)
            .await
            .unwrap();
        let got = in_company(&pool, &company, async |c| app::settings::history(c).await)
            .await
            .unwrap();
        let s = |v: &str| Some(v.to_string());
        let e = |what: &str, field: &str, old, new, by: &str| {
            (
                what.into(),
                field.into(),
                old,
                new,
                by.into(),
                today.clone(),
            )
        };
        let ops = "Department Operations";
        assert_eq!(
            got,
            vec![
                e("Holiday", "Date", None, s("25/12/2026"), "Sam Former"),
                e(ops, "Name", s("Ops"), s("Operations"), "Jordan Lee"),
                e(ops, "Name", None, s("Ops"), "Jordan Lee"),
            ]
        );
    }

    #[sqlx::test(migrations = "../migrations")]
    async fn departments_and_document_kinds_record_each_add_rename_and_archive(owner: PgPool) {
        use app::ListRow;
        use app::settings::{named, save_named};
        let pool = app_pool(&owner, 1).await;
        app::auth::sign_up(&pool, form("jordan@brightwell.test", "harbour-lamp-41"))
            .await
            .unwrap();
        let (company, user): (String, String) =
            sqlx::query_as("select company_id::text, id::text from app_user")
                .fetch_one(&owner)
                .await
                .unwrap();
        let row = |id: &str, name: &str, sensitive: bool| ListRow {
            id: id.into(),
            name: name.into(),
            sensitive: sensitive.then(|| "on".into()),
            archived: None,
        };
        let gone = |id: &str| ListRow {
            archived: Some("on".into()),
            ..row(id, "", false)
        };
        let save = async |kinds: bool, rows: Vec<ListRow>| {
            in_company(&pool, &company, async |c| {
                save_named(c, &user, kinds, &rows).await
            })
            .await
            .unwrap()
        };
        let list = async |kinds: bool| {
            in_company(&pool, &company, async |c| named(c, kinds).await)
                .await
                .unwrap()
        };
        let history = async |entity: &str| -> Vec<(String, Option<String>, Option<String>)> {
            sqlx::query_as(
                "select field, old_value, new_value from field_change
                 where entity = $1 and employee_id is null and source = 'manual'
                   and changed_by_name = 'Jordan Lee' order by id",
            )
            .bind(entity)
            .fetch_all(&owner)
            .await
            .unwrap()
        };
        let h = |f: &str, old: Option<&str>, new: Option<&str>| {
            (f.to_owned(), old.map(Into::into), new.map(Into::into))
        };

        // Departments: added (trimmed, a blank-named one refused), renamed, archived
        assert_eq!(
            save(false, vec![row("", " Sales ", false), row("", " ", false)]).await,
            Err((1, "name"))
        );
        assert_eq!(
            save(
                false,
                vec![row("", " Sales ", false), row("", "Ops", false)]
            )
            .await,
            Ok(())
        );
        let d = list(false).await;
        assert_eq!(
            d.iter().map(|d| d.1.as_str()).collect::<Vec<_>>(),
            ["Ops", "Sales"]
        );
        let (ops, sales) = (d[0].0.clone(), d[1].0.clone());
        assert_eq!(
            save(false, vec![row(&ops, "Operations", false), gone(&sales)]).await,
            Ok(())
        );
        assert_eq!(
            list(false).await,
            [(ops.clone(), "Operations".to_owned(), false)]
        );
        let dh = history("department").await;
        assert_eq!(
            dh[..2],
            [h("name", None, Some("Sales")), h("name", None, Some("Ops"))]
        );
        // archives are written before renames
        assert_eq!(
            (dh.len(), dh[2].0.as_str(), dh[2].1.as_deref()),
            (4, "archived_at", None)
        );
        assert_eq!(dh[3], h("name", Some("Ops"), Some("Operations")));

        // an archived name stays taken, in any case; so does another row's in the same save
        assert_eq!(
            save(
                false,
                vec![row(&ops, "Operations", false), row("", "SALES", false)]
            )
            .await,
            Err((1, "taken"))
        );
        assert_eq!(
            save(
                false,
                vec![row(&ops, "Operations", false), row("", "operations", false)]
            )
            .await,
            Err((1, "taken"))
        );
        assert_eq!(history("department").await.len(), 4);

        // Document kinds: sensitive unless unticked; a saved one keeps its name and sensitivity
        assert_eq!(
            save(
                true,
                vec![row("", "Contract", true), row("", "Payslip", false)]
            )
            .await,
            Ok(())
        );
        let k = list(true).await;
        assert_eq!(
            k.iter().map(|k| (k.1.as_str(), k.2)).collect::<Vec<_>>(),
            [("Contract", true), ("Payslip", false)]
        );
        let (contract, payslip) = (k[0].0.clone(), k[1].0.clone());
        assert_eq!(
            save(true, vec![row(&contract, "Renamed", false), gone(&payslip)]).await,
            Ok(())
        );
        assert_eq!(list(true).await, [(contract, "Contract".to_owned(), true)]);
        let kh = history("document_kind").await;
        assert_eq!(
            kh[..4],
            [
                h("name", None, Some("Contract")),
                h("sensitive", None, Some("true")),
                h("name", None, Some("Payslip")),
                h("sensitive", None, Some("false")),
            ]
        );
        assert_eq!((kh.len(), kh[4].0.as_str()), (5, "archived_at"));
        assert_eq!(
            save(true, vec![row("", "payslip", true)]).await,
            Err((0, "taken"))
        );
    }
}
