// [DEPRECATED 2026-11] 匿名頻道功能已停用，檔案保留供日後參考，
// 不再納入編譯。詳見 src/webpage/anonymous/。
// pub mod anonymous;
pub mod audit;
pub mod auth;
pub mod image;
pub mod leaderboard;
pub mod penalty;
pub mod ping;
pub mod profile;
pub mod setting;
pub mod video;
pub mod wheel;

use crate::error::ServerError;
use actix_cors::Cors;
use actix_web::{App, HttpServer, web};

/// Run a blocking SQLite transaction on the blocking thread pool and return
/// the value produced by `f`.
///
/// rusqlite is synchronous; executing it on an actix worker would stall every
/// other request handled by that worker until the query finishes. Responses
/// (`HttpResponse`) are not `Send`, so handlers build them after this returns.
pub async fn with_transaction_value<T, F>(f: F) -> Result<T, ServerError>
where
    F: FnOnce(&rusqlite::Transaction<'_>) -> Result<T, ServerError> + Send + 'static,
    T: Send + 'static,
{
    run_blocking(move || {
        let mut connection = crate::database::get_connection()?;
        let transaction = connection.transaction()?;
        let value = f(&transaction)?;
        transaction.commit()?;
        Ok(value)
    })
    .await
}

/// Run a blocking SQLite transaction like [`with_transaction_value`], but also
/// write the audit records the closure produced after a successful commit.
///
/// The closure builds records while before/after data is still available;
/// records are emitted inside the blocking pool only once the commit succeeds.
pub async fn with_transaction_value_audited<T, F>(f: F) -> Result<T, ServerError>
where
    F: FnOnce(
            &rusqlite::Transaction<'_>,
        ) -> Result<(T, Vec<crate::audit::AuditRecord>), ServerError>
        + Send
        + 'static,
    T: Send + 'static,
{
    run_blocking(move || {
        let mut connection = crate::database::get_connection()?;
        let transaction = connection.transaction()?;
        let (value, records) = f(&transaction)?;
        transaction.commit()?;
        for record in records {
            crate::audit::record(record);
        }
        Ok(value)
    })
    .await
}

/// Run an arbitrary blocking task (for example a database backup) off the
/// actix worker thread.
pub async fn run_blocking<T, F>(f: F) -> Result<T, ServerError>
where
    F: FnOnce() -> Result<T, ServerError> + Send + 'static,
    T: Send + 'static,
{
    web::block(f)
        .await
        .map_err(|err| ServerError::Internal(err.to_string()))?
}

pub async fn run() -> Result<(), ServerError> {
    let server = HttpServer::new(|| {
        let cors = Cors::default()
            .allowed_origin("http://localhost:5173")
            .allowed_origin("https://mercuryland.pp.ua")
            .allowed_origin("https://www.mercuryland.pp.ua")
            .allow_any_header()
            .expose_headers(["X-Total-Count"])
            .allowed_methods(vec!["GET", "POST"]);

        App::new()
            .wrap(cors)
            .service(ping::handler)
            .service(auth::login::login_handler)
            .service(auth::discord_oauth::start_handler)
            .service(auth::discord_oauth::callback_handler)
            .service(auth::link::start_handler)
            .service(auth::link::unlink_handler)
            .service(auth::link::google_listener_start_handler)
            .service(auth::google::callback_handler)
            .service(auth::google::listener_status_handler)
            .service(auth::tick::handler)
            .service(auth::logout::handler)
            .service(audit::list::handler)
            .service(audit::actors::handler)
            .service(wheel::submit::handler)
            .service(video::list::handler)
            .service(video::upload::handler)
            .service(video::insert::handler)
            .service(video::delete::handler)
            .service(video::update::handler)
            .service(video::metadata::handler)
            .service(leaderboard::get::handler)
            .service(penalty::list::handler)
            .service(penalty::insert::handler)
            .service(penalty::delete::handler)
            .service(penalty::update::handler)
            .service(penalty::detail::handler)
            .service(penalty::update_detail::handler)
            .service(penalty::update_history::handler)
            .service(profile::me::handler)
            .service(profile::transactions::handler)
            .service(setting::backup::handler)
            .service(setting::get::handler)
            .service(setting::set::handler)
            .service(image::upload::handler)
            .service(image::get::handler)
    })
    .bind(("0.0.0.0", 8080))?
    .run();

    // actix-web 原生支援，收到訊號後會等現有請求處理完再退出
    let server_handle = server.handle();

    tokio::select! {
        res = server => res?,
        _ = tokio::signal::ctrl_c() => {
            server_handle.stop(true).await; // true = graceful
        }
    }

    Ok(())
}
