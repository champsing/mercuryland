-- 使用者 YouTube 補充欄位：個人頁要顯示頻道頭像與會員徽章。
-- `youtube_thumbnail` 為頻道頭像網址（綁定或聊天室監聽器寫入，可為 NULL）；
-- `sponsor_seen_at` 為監聽器最後一次看到該使用者以會員身分留言的時間
-- （會員為月費制，API 以 30 天內見過為「目前是會員」，可為 NULL）。
ALTER TABLE `user` ADD COLUMN `youtube_thumbnail` TEXT;
ALTER TABLE `user` ADD COLUMN `sponsor_seen_at` DATETIME;
