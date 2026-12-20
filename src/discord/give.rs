use crate::{
    audit::{self, Actor, AuditRecord, Category},
    config::CONFIG,
    database::{self, coin_transaction::CoinTransaction, user::User as CoinUser},
    error::ServerError,
};
use chrono::Utc;
use poise;

#[poise::command(slash_command)]
pub async fn give(
    ctx: super::Context<'_>,
    channel: String,
    amount: i64,
) -> Result<(), ServerError> {
    if CONFIG.discord.admin.contains(&ctx.author().id.get()) {
        let admin_id = ctx.author().id.get();
        let mut display = String::new();
        let mut audit_payload: Option<(CoinUser, CoinUser)> = None;
        {
            let mut connection = database::get_connection()?;
            let transaction = connection.transaction()?;
            if let Some(mut u) = CoinUser::by_youtube(channel.clone(), &transaction)? {
                let before = u.clone();
                display = u.display.clone();
                u.coin += amount;
                u.update(&transaction)?;

                // 交易記錄與 user 更新同一個 transaction；amount/balance/source
                // 與 coin.adjust 稽核一致。/give 不會改動 user.updated_at，
                // 所以 created_at 記錄實際調整的當下時間。
                let mut coin_transaction = CoinTransaction {
                    id: 0,
                    user_id: u.id,
                    action: String::from("adjust"),
                    amount,
                    balance: u.coin,
                    source: String::from("discord:/give"),
                    extra: None,
                    created_at: Utc::now(),
                };
                coin_transaction.insert(&transaction)?;

                audit_payload = Some((before, u));
            }
            transaction.commit()?;

            if let Some((before, after)) = audit_payload {
                audit::record(
                    AuditRecord::new(Category::Coin, Actor::discord(admin_id), "coin.adjust")
                        .target("user", after.id)
                        .before(&before)
                        .after(&after)
                        .amount(amount)
                        .balance(after.coin)
                        .source("discord:/give"),
                );
            }
        }
        ctx.say(format!(
            "成功给 {} (`{}`) 添加了 {} 水星币",
            display, channel, amount
        ))
        .await?;
    } else {
        ctx.say("您没有权限").await?;
    }

    Ok(())
}
