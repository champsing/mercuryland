use mercury_land::{discord, error::ServerError, webpage, youtube};
use tokio::signal;

#[tokio::main] // 使用 tokio 提供的 macro
async fn main() -> Result<(), ServerError> {
    env_logger::init();
    mercury_land::audit::init();
    // Detached: a maintenance failure must never bring down the server.
    let _audit_task = tokio::spawn(mercury_land::audit::maintenance_loop());
    mercury_land::database::init()?;

    println!("======== server starting! ========");

    // 每個任務各自監督：不論是回傳錯誤還是意外正常結束，都記錄並在 60 秒後重啟。
    // 只有 Ctrl+C 會讓主程序結束（程序結束時 tokio runtime 會收掉所有任務）。
    let _webpage_task = tokio::spawn(async {
        loop {
            match webpage::run().await {
                Ok(()) => log::info!("restarting, webpage task finished"),
                Err(err) => log::error!("restarting, webpage failed: {:?}", err),
            }
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        }
    });

    let _discord_task = tokio::spawn(async {
        loop {
            match discord::run().await {
                Ok(()) => log::info!("restarting, discord bot task finished"),
                Err(err) => log::error!("restarting, discord bot failed: {:?}", err),
            }
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        }
    });

    let _youtube_task = tokio::spawn(async {
        loop {
            match youtube::run().await {
                Ok(()) => log::info!("restarting, youtube task finished"),
                Err(err) => log::error!("restarting, youtube bot failed: {:?}", err),
            }
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        }
    });

    signal::ctrl_c().await.ok();

    println!("\n======== Received Ctrl+C, shutting down... ========");

    println!("======== server stopped! ========");
    Ok(())
}
