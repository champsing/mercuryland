use crate::{
    audit::{self, Actor, AuditRecord, Category},
    coin::youtube::User,
    database::{self},
    error::ServerError,
    webpage::auth::link::{start_discord_link, start_google_link},
};
use chrono::Utc;
use poise::{self, reply::CreateReply};

async fn check_exist(context: super::Context<'_>) -> Result<bool, ServerError> {
    let mut connection = database::get_connection()?;
    let transaction = connection.transaction()?;
    let existence = match User::by_discord(context.author().id.get().to_string(), &transaction) {
        Ok(Some(_)) => true,
        Ok(None) => false,
        Err(_) => return Err(String::from("Account already linked").into()),
    };
    Ok(existence)
}

#[poise::command(slash_command)]
pub async fn link(ctx: super::Context<'_>) -> Result<(), ServerError> {
    let author = ctx.author();

    if check_exist(ctx).await? == true {
        ctx.send(
            CreateReply::default()
            .content(format!("您已經將本帳號連結到某個 YouTube 頻道了。\n如要綁定其他 YouTube 頻道，請先使用 {} 解除連結或使用不同 Discord 帳號。", super::command_mentions::get("unlink").unwrap_or("/unlink")))
            .ephemeral(true)
        ).await?;
        return Ok(());
    }

    // Each authorize URL carries its own one-time link intent (10 minutes).
    let discord_url = match start_discord_link(author.id.get()) {
        Ok(url) => Some(url),
        Err(err) => {
            log::error!("Discord /link: Discord authorize URL unavailable: {err}");
            None
        }
    };
    let google_url = match start_google_link(author.id.get()) {
        Ok(url) => Some(url),
        Err(err) => {
            log::error!("Discord /link: Google authorize URL unavailable: {err}");
            None
        }
    };

    if discord_url.is_none() && google_url.is_none() {
        ctx.send(
            CreateReply::default()
                .content("連結功能尚未設定，請稍後再試或聯絡管理員。")
                .ephemeral(true),
        )
        .await?;
        return Ok(());
    }

    let mut message = String::from("請透過以下任一方式，將您的 Discord 帳號連結至 YouTube 頻道：");

    if let Some(url) = discord_url {
        message.push_str(&format!(
            "\n\n- [透過 Discord 連結 YouTube]({url})\n  請先在 Discord 使用者設定 → 連結 頁面綁定您的 YouTube 帳號，再點擊上方連結完成授權。"
        ));
    }

    if let Some(url) = google_url {
        message.push_str(&format!(
            "\n\n- [透過 Google 授權]({url})\n  登入您的 Google 帳號並同意授權後，即可完成連結。"
        ));
    }

    ctx.send(CreateReply::default().content(message).ephemeral(true))
        .await?;
    Ok(())
}

#[poise::command(slash_command)]
pub async fn unlink(ctx: super::Context<'_>) -> Result<(), ServerError> {
    if check_exist(ctx).await? == false {
        ctx.send(
            CreateReply::default()
                .content(format!(
                    "您還沒有將本帳號連結到 YouTube 頻道。\n如要綁定 YouTube 頻道，請使用 {}。",
                    super::command_mentions::get("link").unwrap_or("/link")
                ))
                .ephemeral(true),
        )
        .await?;
        return Ok(());
    }

    let mut id_not_found = false;
    // Here should be the database connection to store the channel id
    let _ = {
        let mut connection = database::get_connection()?;
        let transaction = connection.transaction()?;

        let _ = match User::by_discord(ctx.author().id.get().to_string(), &transaction) {
            Ok(Some(mut r)) => {
                let before = r.clone();
                r.discord = None;
                r.updated_at = Utc::now();
                r.update(&transaction)?;
                transaction.commit()?;

                audit::record(
                    AuditRecord::new(
                        Category::User,
                        Actor::discord(ctx.author().id.get()),
                        "user.unlink",
                    )
                    .target("user", r.id)
                    .before(&before)
                    .after(&r)
                    .source("discord:/unlink"),
                );
            }
            Ok(None) => id_not_found = true,
            Err(_) => return Err(String::from("Account not yet linked").into()),
        };
    };

    if id_not_found {
        ctx.send(
            CreateReply::default()
                .content(format!(
                    "您還沒有將本帳號連結到 YouTube 頻道。\n如要綁定 YouTube 頻道，請使用 {}。",
                    super::command_mentions::get("link").unwrap_or("/link")
                ))
                .ephemeral(true),
        )
        .await?;
        return Ok(());
    }

    ctx.reply("您已成功解除連結您的 YouTube 頻道。").await?;
    Ok(())
}
