-- 伺服器端連結冷卻：綁定成功時記錄時間，同一個 Discord 帳號
-- 2 小時內只能成功綁定一次 YouTube 頻道（解綁不重置）。
CREATE TABLE IF NOT EXISTS `link_cooldown` (
    `discord_id` BIGINT PRIMARY KEY,
    `last_linked_at` DATETIME NOT NULL
);
