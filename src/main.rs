use mercury_land::{discord, error::ServerError, webpage, youtube};
use tokio::signal;

#[tokio::main] // 使用 tokio 提供的 macro
async fn main() -> Result<(), ServerError> {
    env_logger::init();
    mercury_land::audit::init();
    // Detached: a prune failure must never bring down the server.
    let _audit_task = tokio::spawn(mercury_land::audit::prune_loop());
    mercury_land::database::init()?;
    mercury_land::anonymous::init().await?;
    // Retries guardian envelopes that could not be sent at submission time.
    tokio::spawn(mercury_land::anonymous::retry_loop());

    println!("======== server starting! ========");

    // 使用 tokio::spawn 建立並行任務
    let webpage_task = tokio::spawn(async {
        loop {
            match webpage::run().await {
                Ok(()) => break, // 收到停機訊號，優雅退出
                Err(err) => {
                    log::error!("restarting, webpage failed: {:?}", err);
                    tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                }
            }
        }
    });

    let discord_task = tokio::spawn(async {
        loop {
            match discord::run().await {
                Ok(()) => break,
                Err(err) => {
                    log::error!("restarting, discord bot failed: {:?}", err);
                    tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                }
            }
        }
    });

    let youtube_task = tokio::spawn(async {
        loop {
            match youtube::run().await {
                Ok(()) => break,
                Err(err) => {
                    log::error!("restarting, youtube bot failed: {:?}", err);
                    tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                }
            }
        }
    });

    // 等待所有任務完成，或監聽主進程的停機訊號
    tokio::select! {
        _ = webpage_task => log::info!("Webpage task finished"),
        _ = discord_task => log::info!("Discord task finished"),
        _ = youtube_task => log::info!("Youtube task finished"),
        _ = shutdown_signal() => {
            println!("\n======== Received shutdown signal, shutting down... ========");
        }
    }

    // The anonymous UID is encrypted per message to the guardian's public
    // key, so a shutdown has nothing to flush. SIGTERM is still handled so
    // the container can stop without waiting for Docker's SIGKILL.
    println!("======== server stopped! ========");
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        match signal::unix::signal(signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                let _ = signal.recv().await;
            }
            Err(err) => {
                log::error!("failed to listen for SIGTERM: {err}");
                std::future::pending::<()>().await;
            }
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {}
        _ = terminate => {}
    }
}
