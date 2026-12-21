use super::config::CoinConfig;
use crate::database::coin_transaction::CoinTransaction;
pub use crate::database::user::User;
use crate::{
    audit::{self, Actor, AuditRecord, Category},
    database::get_connection,
    error::ServerError,
};
use chrono::{DateTime, TimeDelta, Utc};
use rusqlite::Transaction;
use std::{cmp::min, collections::HashMap};

pub struct CoinChatManager {
    config: CoinConfig,
    refresh: DateTime<Utc>,
    quota: HashMap<String, i64>,
    spam: HashMap<String, DateTime<Utc>>,
}

impl CoinChatManager {
    pub fn new() -> Self {
        Self {
            config: CoinConfig,
            refresh: Utc::now(),
            quota: HashMap::new(),
            spam: HashMap::new(),
        }
    }

    pub fn chat(
        &mut self,
        author_id: &String,
        author_name: &String,
        is_sponsor: bool,
        event_type: &String,
        now: DateTime<Utc>,
        profile_image_url: Option<&str>,
    ) -> Result<(), ServerError> {
        let coin = if is_text_message(event_type) && !self.is_spam(author_id, now) {
            self.reset_quota(now);

            // initial coin based on if user exists
            let coin = if self.quota.contains_key(author_id) {
                self.config.coin_per_message(is_sponsor)
            } else {
                self.config.first_message_coin(is_sponsor)
            };
            // apply quota
            self.apply_quota(coin, author_id, is_sponsor)
        } else {
            0
        };

        if coin != 0 {
            println!("[+] user {} receive ${}", author_id, coin);

            let mut connection = get_connection()?;
            let transaction = connection.transaction()?;

            let (user, before) = award_coins(
                &transaction,
                author_id,
                author_name,
                coin,
                now,
                event_type,
                is_sponsor,
                profile_image_url,
            )?;

            transaction.commit()?;

            audit::record(coin_earn_record(
                &user,
                before.as_ref(),
                coin,
                event_type,
                is_sponsor,
            ));
        }

        Ok(())
    }

    fn is_spam(&mut self, author_id: &String, now: DateTime<Utc>) -> bool {
        let is_spam = self.spam.contains_key(author_id)
            && now < self.spam[author_id] + TimeDelta::seconds(30);

        if !is_spam {
            self.spam.insert(author_id.clone(), now);
        }

        is_spam
    }

    fn reset_quota(&mut self, now: DateTime<Utc>) {
        if now > self.refresh + TimeDelta::days(1) {
            self.refresh += TimeDelta::days(1);
            self.quota.clear();
        }
    }

    fn apply_quota(&mut self, coin: i64, author: &String, is_sponsor: bool) -> i64 {
        let remaining = self
            .quota
            .entry(author.clone())
            .or_insert(self.config.daily_quota(is_sponsor));

        let coin = min(coin, *remaining);
        *remaining -= coin;
        coin
    }
}

/// Write one live-chat award to the database: upsert the user row, then append
/// the matching `coin_transaction` ledger row inside the same transaction (the
/// caller commits). Returns the user after the award and the state before it,
/// so the caller can build the `coin.earn` audit record after committing.
fn award_coins(
    transaction: &Transaction,
    author_id: &str,
    author_name: &str,
    coin: i64,
    now: DateTime<Utc>,
    event_type: &str,
    is_sponsor: bool,
    profile_image_url: Option<&str>,
) -> Result<(User, Option<User>), ServerError> {
    let before = User::by_youtube(author_id, transaction)?;
    let user = if let Some(mut user) = before.clone() {
        user.coin += coin;
        user.updated_at = now;
        user.display = author_name.to_string();
        // 頭像：只有拿到新值時才覆寫，不把已儲存的網址清成 None。
        if let Some(url) = profile_image_url {
            user.youtube_thumbnail = Some(url.to_string());
        }
        // 會員：見到會員留言就刷新時間；非會員訊息不清除（會員為月費制，
        // 由 API 以 30 天窗口判斷是否仍為會員）。
        if is_sponsor {
            user.sponsor_seen_at = Some(now);
        }
        user.update(transaction)?;
        user
    } else {
        let mut user = User {
            id: 0, // Will be set by autoincrement
            youtube: author_id.to_string(),
            discord: None,
            coin,
            display: author_name.to_string(),
            updated_at: now,
            youtube_thumbnail: profile_image_url.map(str::to_string),
            sponsor_seen_at: is_sponsor.then_some(now),
        };
        user.insert(transaction)?;
        user
    };

    // 交易記錄與 user 更新同一個 transaction；amount/balance/source/extra
    // 與 coin.earn 稽核完全一致，created_at 與 updated_at 同為 now。
    if user.id != 0 {
        let mut coin_transaction = CoinTransaction {
            id: 0,
            user_id: user.id,
            action: String::from("earn"),
            amount: coin,
            balance: user.coin,
            source: String::from("youtube:live_chat"),
            extra: Some(
                serde_json::json!({
                    "event_type": event_type,
                    "is_sponsor": is_sponsor,
                })
                .to_string(),
            ),
            created_at: now,
        };
        coin_transaction.insert(transaction)?;
    } else {
        log::warn!(
            "skip coin_transaction: user {} has no assigned id",
            user.youtube
        );
    }

    Ok((user, before))
}

/// Build the audit record for one live-chat coin award.
fn coin_earn_record(
    user: &User,
    before: Option<&User>,
    coin: i64,
    event_type: &str,
    is_sponsor: bool,
) -> AuditRecord {
    // `insert` now populates `id`; fall back to the YouTube id if a legacy row
    // somehow has no id yet.
    let target_id = if user.id != 0 {
        user.id.to_string()
    } else {
        user.youtube.clone()
    };

    AuditRecord::new(
        Category::Coin,
        Actor::youtube(user.youtube.clone()),
        "coin.earn",
    )
    .target("user", target_id)
    .before_opt(before)
    .after(user)
    .amount(coin)
    .balance(user.coin)
    .source("youtube:live_chat")
    .extra(serde_json::json!({
        "event_type": event_type,
        "is_sponsor": is_sponsor,
    }))
}

fn is_text_message(event_type: &String) -> bool {
    event_type == "textMessageEvent"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database;
    use chrono::TimeDelta;
    use rusqlite::Connection;

    #[test]
    fn spam_detection_blocks_frequent_messages() {
        let mut manager = CoinChatManager::new();
        let author = String::from("author");
        let now = Utc::now();

        assert!(!manager.is_spam(&author, now));
        assert!(manager.is_spam(&author, now + TimeDelta::seconds(10)));
        assert!(!manager.is_spam(&author, now + TimeDelta::seconds(31)));
    }

    #[test]
    fn reset_quota_clears_after_day_rollover() {
        let mut manager = CoinChatManager::new();
        let author = String::from("author");

        manager.quota.insert(author.clone(), 5);
        manager.refresh -= TimeDelta::days(2);

        let now = manager.refresh + TimeDelta::days(2);
        manager.reset_quota(now);

        assert!(manager.quota.is_empty());
        assert!(now - manager.refresh <= TimeDelta::days(1));
    }

    #[test]
    fn apply_quota_limits_daily_allowance() {
        let mut manager = CoinChatManager::new();
        let author = String::from("author");

        let awarded = manager.apply_quota(40, &author, false);
        assert_eq!(awarded, 40);

        let second_award = manager.apply_quota(40, &author, false);
        assert_eq!(second_award, 10);

        let third_award = manager.apply_quota(10, &author, false);
        assert_eq!(third_award, 0);
    }

    #[test]
    fn sponsor_quota_is_larger() {
        let mut manager = CoinChatManager::new();
        let author = String::from("member");

        let first = manager.apply_quota(120, &author, true);
        assert_eq!(first, 100);
        let second = manager.apply_quota(10, &author, true);
        assert_eq!(second, 0);
    }

    #[test]
    fn is_text_message_matches_expected_type() {
        assert!(is_text_message(&"textMessageEvent".to_string()));
        assert!(!is_text_message(&"superChatEvent".to_string()));
    }

    fn user_with_coin(id: i64, coin: i64) -> User {
        User {
            id,
            youtube: String::from("channel-id"),
            discord: None,
            coin,
            display: String::from("Display"),
            updated_at: Utc::now(),
            youtube_thumbnail: None,
            sponsor_seen_at: None,
        }
    }

    #[test]
    fn coin_earn_record_has_one_expected_award() {
        let before = user_with_coin(7, 10);
        let after = user_with_coin(7, 15);

        let record = coin_earn_record(&after, Some(&before), 5, "textMessageEvent", true);
        let value = serde_json::to_value(&record).expect("audit record serializes");

        assert_eq!(value["category"], "coin");
        assert_eq!(value["action"], "coin.earn");
        assert_eq!(value["amount"], 5);
        assert_eq!(value["balance"], 15);
        assert_eq!(value["target"]["table"], "user");
        assert_eq!(value["target"]["id"], "7");
        assert_eq!(value["before"]["coin"], 10);
        assert_eq!(value["after"]["coin"], 15);
        assert_eq!(value["source"], "youtube:live_chat");
        assert_eq!(value["extra"]["event_type"], "textMessageEvent");
        assert_eq!(value["extra"]["is_sponsor"], true);
    }

    #[test]
    fn award_coins_writes_one_matching_coin_transaction() -> Result<(), ServerError> {
        let mut conn = Connection::open_in_memory()?;
        let tran = conn.transaction()?;
        database::migration::run_migration(&tran)?;
        tran.commit()?;

        let tran = conn.transaction()?;
        let now = Utc::now();

        // First message: the user does not exist yet and is inserted.
        let (user, before) = award_coins(
            &tran,
            "channel-ledger",
            "Display",
            10,
            now,
            "textMessageEvent",
            false,
            None,
        )?;
        assert!(before.is_none(), "a new user has no previous state");
        assert!(
            user.id != 0,
            "insert must assign the id before the ledger row"
        );

        let (rows, total) = CoinTransaction::by_user(user.id, 10, 0, &tran)?;
        assert_eq!(total, 1, "one award must write exactly one ledger row");
        assert_eq!(rows[0].user_id, user.id);
        assert_eq!(rows[0].action, "earn");
        assert_eq!(rows[0].amount, 10);
        assert_eq!(rows[0].balance, 10, "balance must be the post-award coin");
        assert_eq!(rows[0].source, "youtube:live_chat");
        assert_eq!(rows[0].created_at, now, "created_at matches updated_at");
        let extra: serde_json::Value =
            serde_json::from_str(rows[0].extra.as_deref().expect("earn carries extra"))?;
        assert_eq!(extra["event_type"], "textMessageEvent");
        assert_eq!(extra["is_sponsor"], false);

        // Second award updates the same user; the newest row carries the new balance.
        let (user, before) = award_coins(
            &tran,
            "channel-ledger",
            "Display",
            5,
            now,
            "textMessageEvent",
            true,
            None,
        )?;
        assert!(before.is_some(), "an existing user has a previous state");
        assert_eq!(user.coin, 15);

        let (rows, total) = CoinTransaction::by_user(user.id, 10, 0, &tran)?;
        assert_eq!(total, 2);
        assert_eq!(rows[0].amount, 5, "rows come back newest first");
        assert_eq!(rows[0].balance, 15);
        let extra: serde_json::Value =
            serde_json::from_str(rows[0].extra.as_deref().expect("earn carries extra"))?;
        assert_eq!(extra["is_sponsor"], true);

        tran.commit()?;
        Ok(())
    }

    #[test]
    fn award_coins_persists_thumbnail_and_sponsor_seen_at() -> Result<(), ServerError> {
        let mut conn = Connection::open_in_memory()?;
        let tran = conn.transaction()?;
        database::migration::run_migration(&tran)?;
        tran.commit()?;

        let tran = conn.transaction()?;
        let now = Utc::now();

        // 會員留言 + 帶頭像：新使用者要同時寫入兩個新欄位。
        let (user, _) = award_coins(
            &tran,
            "channel-sponsor",
            "Display",
            10,
            now,
            "textMessageEvent",
            true,
            Some("https://example.com/avatar.png"),
        )?;
        assert_eq!(
            user.youtube_thumbnail.as_deref(),
            Some("https://example.com/avatar.png")
        );
        assert_eq!(user.sponsor_seen_at, Some(now));

        // 再讀一次確認有真的進資料庫。
        let reloaded = User::by_youtube("channel-sponsor", &tran)?.expect("row must survive");
        assert_eq!(
            reloaded.youtube_thumbnail.as_deref(),
            Some("https://example.com/avatar.png")
        );
        assert_eq!(reloaded.sponsor_seen_at, Some(now));

        // 非會員訊息且沒帶頭像：不能清掉已儲存的頭像或會員時間。
        let later = now + TimeDelta::minutes(5);
        let (user, _) = award_coins(
            &tran,
            "channel-sponsor",
            "Display",
            5,
            later,
            "textMessageEvent",
            false,
            None,
        )?;
        assert_eq!(
            user.youtube_thumbnail.as_deref(),
            Some("https://example.com/avatar.png"),
            "None must not overwrite a stored thumbnail"
        );
        assert_eq!(
            user.sponsor_seen_at,
            Some(now),
            "non-sponsor message must not clear sponsor_seen_at"
        );

        // 會員再次留言刷新 sponsor_seen_at，頭像換新值。
        let even_later = now + TimeDelta::minutes(10);
        let (user, _) = award_coins(
            &tran,
            "channel-sponsor",
            "Display",
            5,
            even_later,
            "textMessageEvent",
            true,
            Some("https://example.com/avatar2.png"),
        )?;
        assert_eq!(
            user.youtube_thumbnail.as_deref(),
            Some("https://example.com/avatar2.png")
        );
        assert_eq!(user.sponsor_seen_at, Some(even_later));

        tran.commit()?;
        Ok(())
    }
}
