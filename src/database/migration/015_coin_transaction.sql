-- 水星幣交易記錄：user.coin 每次變動時，於同一個交易內同步寫入一列。
-- amount 為帶正負號的變動量，balance 為交易後餘額；
-- extra 為對應 coin.* 稽核記錄 extra JSON 的字串（可為 NULL）。
CREATE TABLE IF NOT EXISTS `coin_transaction` (
    `id` INTEGER PRIMARY KEY AUTOINCREMENT,
    `user_id` INTEGER NOT NULL,
    `action` TEXT NOT NULL,
    `amount` INTEGER NOT NULL,
    `balance` INTEGER NOT NULL,
    `source` TEXT NOT NULL,
    `extra` TEXT,
    `created_at` DATETIME NOT NULL
);

CREATE INDEX IF NOT EXISTS `coin_transaction_i0`
    ON `coin_transaction` (`user_id`, `id` DESC);
