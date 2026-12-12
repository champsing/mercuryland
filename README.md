# 水星樂園 Mercury Land

> 水星人的夢幻樂園 — 惡靈 Oreki（Mercury Man）粉絲社群官方網站

[![Version](https://img.shields.io/badge/version-2.27.0-blue)](https://github.com/champsing/mercuryland)
[![License](https://img.shields.io/badge/license-Apache%202.0-green)](./LICENSE)
[![Website](https://img.shields.io/badge/website-mercuryland.pp.ua-brightgreen)](https://mercuryland.pp.ua)
[![Check](https://github.com/champsing/mercuryland/actions/workflows/check.yml/badge.svg)](https://github.com/champsing/mercuryland/actions/workflows/check.yml)
[![Publish](https://github.com/champsing/mercuryland/actions/workflows/publish.yml/badge.svg)](https://github.com/champsing/mercuryland/actions/workflows/publish.yml)

---

## 專案簡介

水星樂園（又稱「水星樂園地球分部」）是為馬來西亞實況主**惡靈 Oreki**打造的粉絲社群網站。專案把 **VOD 直播隨選**、**直播懲罰追蹤**、**水星幣虛擬經濟**、**Discord 社群機器人**與 **YouTube 直播聊天室監聽**整合在同一個服務裡。

後端是一個 **Rust** 二進位檔（edition 2024），在 tokio 執行環境中並行運行三個任務：

1. **Web API**：actix-web，監聽 `0.0.0.0:8080`，提供 26 條已註冊的 `/api` 路由。
2. **Discord 機器人**：poise / serenity，提供 10 個頂層斜線指令（含子指令共 20 個）。
3. **YouTube 監聽器**：每 60 秒檢查直播狀態，透過 YouTube Data API v3 讀取聊天室並即時計幣。

匿名發言另有一個獨立的小型 binary（`anonymous_guardian`），部署在 Oreki 的主機上擔任 guardian（bot B），持有解密私鑰。

前端是 **Vue 3 + TypeScript** 製作的暗色系 SPA，使用 Vite 7、vue-router 4、Vuestic UI 與 Tailwind CSS。頁面涵蓋歡迎頁、水星伺服器、直播隨選、直播懲罰、幸運轉盤、水星排行、管理設定、聯絡我們與法務頁面。

### 功能亮點

- **歡迎頁** — 五張全螢幕投影片；桌面版以滾輪逐頁切換，手機版改為正常堆疊捲動。
- **水星伺服器** — 「加入伺服」、「法規與資料」、「地圖檔」三個分頁，集中社群規範與存檔。
- **直播隨選** — VOD 資料庫，支援日期／TAG 篩選、卡片／表格檢視、排序與直播時數計算。
- **直播懲罰** — 以「列表／統計／圖例」分頁呈現；統計頁可依狀態篩選清單、複製名稱並查看圖表。
- **幸運轉盤** — 以 `名稱x權重` 設定權重，抽出下一場懲罰；管理員可廣播結果至 Discord。
- **水星幣** — 由 YouTube 聊天室即時計幣，支援排行榜、加倍卡與加班台時數購買。
- **水星排行** — 水星幣前 50 名，前三名以頒獎台呈現。
- **管理設定** — 資料庫備份、Discord 頻道設定與匿名信封頻道（由 guardian 機器人記錄並在 💀 時揭露）。

---

## 目錄

- [專案架構](#專案架構)
- [技術棧](#技術棧)
- [功能總覽](#功能總覽)
- [前端頁面](#前端頁面)
- [API 文件](#api-文件)
- [Discord 指令](#discord-指令)
- [資料庫結構](#資料庫結構)
- [水星幣經濟](#水星幣經濟)
- [身分驗證](#身分驗證)
- [本地開發](#本地開發)
- [測試](#測試)
- [CI/CD](#cicd)
- [部署](#部署)
- [稽核紀錄（Audit Log）](#稽核紀錄audit-log)
- [專案結構](#專案結構)
- [第三方整合](#第三方整合)
- [開發者備註](#開發者備註)
- [常見問題](#常見問題)
- [貢獻指南](#貢獻指南)
- [授權](#授權)

---

## 專案架構

```
+--------------------------------------------------------------+
|                        mercury_land                          |
|                     data/sqlite.db                           |
|              SQLite (WAL) + r2d2 連線池（上限 10）             |
+--------------------------------------------------------------+
        |                  |                    |
        v                  v                    v
+---------------+  +----------------+  +---------------------+
|  webpage::run |  |  discord::run  |  |    youtube::run     |
|  actix-web 4  |  | poise/serenity |  | YouTube Data API v3 |
|  HTTP :8080   |  |  10 個頂層指令  |  | 直播聊天室監聽 (60s)  |
|  26 條 API    |  |  20 個含子指令  |  | 水星幣即時計幣       |
+---------------+  +----------------+  +---------------------+
```

- 三個任務由 `src/main.rs` 以 `tokio::spawn` 啟動；任一任務失敗時會記錄錯誤，並在 60 秒後重啟。
- 收到 Ctrl+C 時，Web 伺服器會停止接受新請求並優雅關機。
- 匿名發言採雙機器人架構：水星樂園主機的 bot A 以 guardian 的 age X25519 公鑰加密作者 UID，密文寫入資料庫後，再把 JSON 信封送到私有「信封頻道」；Oreki 主機上的 `anonymous_guardian`（bot B）保存密文、張貼紀錄，並在惡靈按下 💀 時揭露。解密私鑰只在 B 上，A 不張貼記錄、也不揭露，沒有關機對照表 dump。
- 三個任務共用同一個 SQLite 連線池與 `data/` 執行期資料。

---

## 技術棧

### 前端（`web/`）

| 類別     | 技術                                                                                          |
| -------- | --------------------------------------------------------------------------------------------- |
| 框架     | Vue 3.4（`<script setup>` SFC）、TypeScript                                                   |
| 建置     | Vite 7、vue-tsc                                                                               |
| 路由     | vue-router 4（history 模式）                                                                  |
| UI       | Vuestic UI 1.10（暗色主題）、Tailwind CSS 3、SCSS                                             |
| HTTP     | axios                                                                                         |
| 圖表     | echarts 6、vue-echarts                                                                        |
| 工具     | @vueuse/core、@vueuse/components                                                              |
| 圖示     | @vicons（Fluent / Ionicons / Tabler / Font Awesome）                                          |
| 轉盤     | vue-wheel-spinner                                                                             |
| 字型     | Google Fonts：Source Sans Pro、Playfair Display、Material Icons                               |
| 測試     | Vitest 4 + jsdom；測試檔與被測 composable 放在同一資料夾                                      |
| 格式化   | Prettier（tabWidth 4）                                                                        |
| 路徑別名 | `@` → `web/`、`@assets` → `web/assets/`、`@styles` → `styles/`、`@components`、`@composables` |

### 後端（Rust，edition 2024）

| 類別     | 技術                                                                        |
| -------- | --------------------------------------------------------------------------- |
| Web      | actix-web 4.9（actix-cors、actix-files、actix-multipart）                   |
| 資料庫   | rusqlite 0.32（bundled SQLite）、r2d2 + r2d2_sqlite、sea-query 0.32         |
| Discord  | poise 0.6.1、serenity 0.12.4                                                |
| YouTube  | google-youtube3 6.0、yup_oauth2（Device Flow）、reqwest                     |
| 認證     | JWT（HMAC-SHA256）、hmac、sha2                                              |
| 執行環境 | tokio 1.44（multi-thread）                                                  |
| 其他     | chrono、uuid（v4/v5/v7）、regex、once_cell、itertools、tempfile、env_logger |

### 資料庫

| 項目     | 內容                                                          |
| -------- | ------------------------------------------------------------- |
| 引擎     | SQLite，單一檔案 `data/sqlite.db`                             |
| 連線設定 | `journal_mode=WAL`、`synchronous=NORMAL`、`busy_timeout=5000` |
| 連線池   | r2d2，最大 10 條連線；另有未關閉連線的除錯追蹤                |
| 版本管理 | `PRAGMA user_version`，目前 **v15**；依序套用 15 個遷移       |
| 約束     | 已開啟 `PRAGMA foreign_keys=ON`；目前尚無 FOREIGN KEY 宣告    |

---

## 功能總覽

### 歡迎頁

- 五張全螢幕投影片，內容由 `web/components/welcome/Slide1.vue` 到 `Slide5.vue` 組成。
- 桌面版以 `welcome-snap-container` 攔截滾輪，一次切換一頁；手機版改用一般垂直捲動。
- `server_info.json` 的 `online` 欄位決定顯示五張投影片或「伺服器關閉中」的 Slide 1。

### 水星伺服器

`/server` 以三個分頁呈現：

| 分頁       | 內容                                                               |
| ---------- | ------------------------------------------------------------------ |
| 加入伺服   | 伺服器狀態、IP、種子碼、版本、Discord 邀請與白名單申請步驟         |
| 法規與資料 | 由 `law_document.json` 渲染的水星法規；`NewLaw` 可在有新版本時啟用 |
| 地圖檔     | 由 `map_archives.json` 產生的地圖存檔列表，點擊後另開新分頁        |

### 直播隨選（VOD）

- 以日期區間與 TAG 篩選；TAG 可切換「符合一項／符合全部」。
- 卡片／表格兩種檢視（偏好記在 `localStorage`）；可依日期或名稱排序。
- 每筆 VOD 可開啟對應的 YouTube 直播連結；管理員可新增、編輯、刪除。
- 新增時可輸入 YouTube 影片 ID，由 `/api/video/metadata` 抓取標題、日期與時長。
- 底部「剩餘時間」摘要與「計算明細」以 `schedule.json` 與目前篩選的 VOD 資料計算計畫、直播、懲罰與課金時數。

### 直播懲罰（Penalty）

`/penalty` 以三個分頁呈現：

| 分頁 | 內容                                                                                                                                                                                                   |
| ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| 列表 | 最新懲罰細長狀態列；日期、搜尋與完成狀態篩選；卡片／表格檢視；日期／名稱／狀態排序；點擊列開啟詳情與時間軸。管理員可新增、編輯。                                                                       |
| 統計 | 現存／完成兩組統計；狀態數量方塊可切換為該狀態的篩選器（使用狀態色）；清單以唯讀文字框呈現，支援 Ctrl+A 與「複製全部／複製未完成…」動態按鈕；另有每日數量堆疊圖與狀態圓餅圖，時間範圍可選 1 天至全部。 |
| 圖例 | 詳細語法標籤與五種完成狀態的說明，以及「無法完成的懲罰與轉換條件」註腳。                                                                                                                               |

懲罰狀態：

| 狀態碼 | 狀態名稱 | 說明               |
| ------ | -------- | ------------------ |
| 0      | 未生效   | 預備懲罰，尚未生效 |
| 1      | 未完成   | 尚未開始嘗試       |
| 2      | 進行中   | 已開始、有進度     |
| 3      | 勉強過   | 以最低標準通過     |
| 4      | 已完成   | 所有條件皆已完成   |

- 詳細內容以 HTML 儲存，支援圖片上傳與嵌入內容；編輯器包含圖片、Steam、YouTube 與自訂語法工具。
- 歷史紀錄以 JSON 陣列保存，詳情頁以時間軸呈現。
- 每次刪除都會把後續懲罰重新壓縮成連續 id，因此 id 會位移；前端不應跨變更快取 id，刪除或更新後必須重新載入清單（清單載入失敗而過期時，管理員的編輯按鈕會停用）。
- `GET /api/penalty/list` 以 `?limit=&offset=` 分頁並回傳 `X-Total-Count`；每筆資料都含完整 `detail` 與 `history`，前端以每頁 500 筆在背景載入全部。

### 幸運轉盤（Wheel）

- 以文字框輸入選項，格式為 `名稱x權重`（例如 `喝水x3`）；未指定權重時視為 1。
- 轉盤使用加權隨機抽出結果；可鎖定左側待抽區、切換是否清除右側結果。
- 需要管理員登入才能將結果廣播到 Discord。
- `POST /api/wheel/submit` 會依日期（UTC+8）建立懲罰資料，並將結果送到 `ChannelPenalty` 設定的頻道。
- 轉盤狀態保存在瀏覽器端，伺服器不保存輪盤設定。

### 水星幣（Mercury Coin）

- YouTube 監聽器每 60 秒確認直播，讀取聊天室文字訊息並即時計幣。
- 計幣規則、加倍卡與加班台時數詳見[水星幣經濟](#水星幣經濟)。
- 可透過 `/coin` 查詢餘額、`/link`／`/unlink` 連結或解除連結 YouTube 頻道。
- 排行榜頁面取水星幣前 50 名。

### 水星排行（Leaderboard）

- 依水星幣餘額由高到低排序，前三名以頒獎台呈現，其餘列為表格。
- 可手動重新整理；頁面顯示按讚暱稱、YouTube 頻道、水星幣與最後更新時間。

### 管理設定（`/settings`）

僅在管理員登入後可操作。頁面改以玻璃質感的 `SettingCard` 卡片呈現，包含三張卡片：

| 卡片       | 功能                                                               |
| ---------- | ------------------------------------------------------------------ |
| 稽核紀錄   | 前往 `/settings/audit`，檢視管理員操作與系統寫入紀錄               |
| 資料庫備份 | 透過 SQLite Backup API 產生備份並下載                              |
| 頻道設定   | 讀寫 `config` 表中的六個 Discord／YouTube 設定值（含匿名信封頻道） |

管理設定頁使用新的玻璃卡片版面（`SettingCard`），在手機上會自動堆疊為單欄。桌面版維持三欄，稽核紀錄卡片位於頻道設定卡片的正下方。「稽核紀錄」卡片會開啟 `/settings/audit`（不在主導覽列中）；該頁提供日期區間、分類、Actor 與 Action 篩選，可展開單筆紀錄檢視變更前後的 JSON 內容，並以每次 100 筆分頁載入、「載入更多」續讀。Actor 欄位會依平台顯示頭像與名稱（Discord 帳號名稱或 YouTube 頻道名稱），並以 Discord／YouTube／管理員圖示標示來源。此頁僅限管理員使用。頁首會顯示前端建置版本（`<package 版本>-<UTC+8 的 YYYYMMDD>+<build UNIX 時間戳>`，由 Vite 寫入 `<head>` 的 `app-version` meta）；頁尾「保留一切權利」旁的 ⓘ 也會開啟「關於」視窗顯示同一個版本。

### 匿名發言（Anonymous）

匿名發言由兩個機器人協作，解密金鑰只存在於 Oreki 的主機：

- **Bot A（水星樂園主機）**：Discord 管理員在頻道執行 `/anonymous create`，放置常駐的「匿名發言」按鈕。點擊按鈕開啟 Modal：內容 1–2000 字，可選填 `http://`／`https://` 圖片 URL。
- **提交與加密**：A 以每次程序啟動隨機產生的 HMAC 金鑰計算 `author_hash`（不可逆，重啟後改變），並把作者 UID 以 guardian 的 age X25519 公鑰加密；明文是 `{schema, anonymous_id, uid, handle, display_name}`，其中的匿名編號會把密文綁定到該則訊息。密文與訊息在同一筆交易中寫入資料庫。
- **公開訊息與信封**：A 在按鈕所在頻道發佈 `匿名水星 #{id}` Embed，接著把 JSON 信封附件送到私有的「匿名信封頻道」。信封包含匿名編號、公開訊息 ID、伺服器／頻道 ID、內容、圖片 URL、作者雜湊、Base64 密文與時間。
- **Bot B（Oreki 主機，`anonymous_guardian`）**：讀取信封後，把密文存進自己的 `data/guardian.db`，在私有「記錄頻道」張貼 `匿名水星 #{id} — 紀錄` Embed（編號、作者雜湊、內容、時間與公開訊息連結），並在信封上按下 ✅。B 離線時會在啟動後補掃信封頻道：資料庫為空時只掃最新一頁，已有資料則從最後一封訊息接續。
- **揭露**：只有惡靈本人對公開匿名訊息按下 💀 才會揭露。B 以自己的 gateway 連線獨立收到該反應，確認 `user_id == revealer` 後只解密該則訊息的密文，查詢目前的成員／使用者資料，並在記錄頻道以紅色 `匿名水星 #{id} — 作者揭露` Embed 回覆原紀錄（顯示名稱、@handle、UID、頭像、原始內容與圖片、時間、雜湊與跳轉連結）。公開訊息本身不變，A 也不會收到解密結果。
- **可靠性**：`anonymous_message.guardian_status` 為 `pending`／`sending`／`sent`。送出失敗的信封由每 60 秒的重試迴圈補送；啟動時會把殘留的 `sending` 重設為 `pending`。公開訊息已發佈但信封尚未送出時當機，也會在重啟後補送。
- **沒有關機 dump**：作者對照表不再存在於記憶體或關機傾印；密文保存在 B 的資料庫，重啟後仍可揭露。B 不提供解密 API 給 A，A 的信封投遞是「只存不解」。
- **頻道成員**：信封頻道只有 A 與 B（可選惡靈），記錄頻道只有 B 與惡靈，A 不在其中；因此 A 的 bot token 讀不到記錄頻道，而它在信封頻道拿到的是沒有私鑰便無法解讀的密文。

### 其他頁面

- **聯絡我們**：Discord 與其他聯絡方式。
- **服務條款 / 隱私權政策**：`/tos`、`/privacy`。
- **404**：所有未匹配路徑顯示 `NotFound.vue`。

---

## 前端頁面

| 路由              | 頁面        | 說明                                                 |
| ----------------- | ----------- | ---------------------------------------------------- |
| `/`               | Welcome     | 五張投影片的歡迎頁                                   |
| `/server`         | Server      | 加入伺服／法規與資料／地圖檔                         |
| `/vod`            | VOD         | 直播隨選、TAG 篩選與時數計算                         |
| `/penalty`        | Penalty     | 列表／統計／圖例                                     |
| `/contact`        | Contact     | 聯絡我們                                             |
| `/wheel`          | Wheel       | 加權幸運轉盤                                         |
| `/tos`            | ToS         | 服務條款                                             |
| `/privacy`        | Privacy     | 隱私權政策                                           |
| `/leaderboard`    | Leaderboard | 水星幣排行與前三名頒獎台                             |
| `/settings`       | Setting     | 管理員設定（導覽列僅在登入後顯示）                   |
| `/settings/audit` | Audit       | 稽核紀錄頁，管理員，從設定頁的按鈕進入，不在主導覽列 |
| 其他路徑          | NotFound    | `/:pathMatch(.*)*` 的 404 頁面                       |

> 路由定義在 `web/router.ts`，共 11 個頁面路由，另有 `/setting` → `/settings` 的重新導向與 1 個 catch-all。

---

## API 文件

所有路由以 `/api` 開頭，由 actix-web 提供，只接受 GET 與 POST。CORS 允許以下來源：

- `http://localhost:5173`
- `https://mercuryland.pp.ua`
- `https://www.mercuryland.pp.ua`

管理員路由需要驗證 JWT。驗證方式依 handler 而異：`/api/setting/*` 使用 `Authorization: Bearer <token>`；VOD、懲罰、轉盤與圖片上傳則讀取請求 body／multipart 中的 `token` 欄位。前端 axios 攔截器會在非白名單請求自動加上 Bearer；白名單包含 penalty list、penalty detail、video list、leaderboard、auth login、auth logout 與 ping。

### 認證

| 方法 | 路徑               | 說明                              | 權限 |
| ---- | ------------------ | --------------------------------- | ---- |
| GET  | `/api/ping`        | 健康檢查                          | 公開 |
| POST | `/api/auth/login`  | 以 Discord `/auth` 驗證碼換取 JWT | 公開 |
| POST | `/api/auth/tick`   | JWT 續期（新的 1 小時有效期）     | 公開 |
| POST | `/api/auth/logout` | 撤銷 JWT（記憶體內登出）          | 公開 |

### 轉盤

| 方法 | 路徑                | 說明                                      | 權限   |
| ---- | ------------------- | ----------------------------------------- | ------ |
| POST | `/api/wheel/submit` | 建立懲罰並廣播至 Discord（token 在 body） | 管理員 |

### VOD

| 方法 | 路徑                     | 說明                            | 權限   |
| ---- | ------------------------ | ------------------------------- | ------ |
| GET  | `/api/video/list`        | 列出全部 VOD                    | 公開   |
| POST | `/api/video/upload-json` | 以 multipart 上傳 JSON 批次匯入 | 管理員 |
| POST | `/api/video/insert`      | 新增單筆 VOD                    | 管理員 |
| POST | `/api/video/delete`      | 刪除 VOD                        | 管理員 |
| POST | `/api/video/update`      | 更新 VOD                        | 管理員 |
| POST | `/api/video/metadata`    | 依 YouTube 影片 ID 抓取後設資料 | 公開   |

### 懲罰

| 方法 | 路徑                          | 說明                                                | 權限   |
| ---- | ----------------------------- | --------------------------------------------------- | ------ |
| GET  | `/api/penalty/list`           | 懲罰列表（`?limit=&offset=`，回傳 `X-Total-Count`） | 公開   |
| GET  | `/api/penalty/detail/{id}`    | 單筆懲罰詳情                                        | 公開   |
| POST | `/api/penalty/insert`         | 新增懲罰                                            | 管理員 |
| POST | `/api/penalty/delete`         | 刪除懲罰                                            | 管理員 |
| POST | `/api/penalty/update`         | 更新懲罰                                            | 管理員 |
| POST | `/api/penalty/detail/update`  | 更新懲罰 HTML 詳情                                  | 管理員 |
| POST | `/api/penalty/history/update` | 更新懲罰歷史紀錄                                    | 管理員 |

### 排行榜與設定

| 方法 | 路徑                  | 說明                      | 權限   |
| ---- | --------------------- | ------------------------- | ------ |
| GET  | `/api/leaderboard`    | 水星幣排行榜              | 公開   |
| GET  | `/api/setting/backup` | 下載 SQLite 備份          | 管理員 |
| GET  | `/api/setting/config` | 讀取設定（需 `?id=0..5`） | 管理員 |
| POST | `/api/setting/config` | 更新設定                  | 管理員 |

### 圖片

| 方法 | 路徑                    | 說明                   | 權限   |
| ---- | ----------------------- | ---------------------- | ------ |
| POST | `/api/image/upload`     | 以 multipart 上傳圖片  | 管理員 |
| GET  | `/api/image/get/{name}` | 依 UUIDv5 名稱取得圖片 | 公開   |

### 稽核

| 方法 | 路徑                | 說明                                                                                                                                                             | 權限   |
| ---- | ------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------ |
| GET  | `/api/audit/list`   | 稽核日誌列表（`?from=&to=&category=&actor=&action=&limit=&offset=`；`from`／`to` 為含端點的 `YYYY-MM-DD`，最長 366 天；相容舊版 `?date=`；回傳 `X-Total-Count`） | 管理員 |
| GET  | `/api/audit/actors` | 依 Discord／YouTube ID 查詢頭像與名稱（`?ids=`／`?youtube=` 逗號分隔，各上限 100 個）                                                                            | 管理員 |

> 已註冊路由共 **26 條**。管理員判定方式：後端解碼 JWT 取得 Discord 使用者 ID，與 `data/config.json` 的 `discord.admin` 清單比對。

---

## Discord 指令

機器人以 poise / serenity 實作，使用全域斜線指令，指令描述與回應皆為繁體中文。共有 10 個頂層指令、20 個含子指令。

| 指令                 | 說明                                                                           |
| -------------------- | ------------------------------------------------------------------------------ |
| `/auth`              | （管理）產生 8 碼英數驗證碼，30 分鐘內有效、單次使用                           |
| `/coin`              | 查詢自己或指定 YouTube 頻道的水星幣餘額                                        |
| `/give`              | （管理）給予或扣除指定使用者的水星幣                                           |
| `/link`              | 連結 Discord 與 YouTube 頻道；同一 Discord 帳號僅能連結一個頻道                |
| `/unlink`            | 解除 Discord 與 YouTube 頻道連結                                               |
| `/help`              | 顯示指令教學                                                                   |
| `/refund close`      | （管理）關閉退款討論串                                                         |
| `/refund reopen`     | （管理）重新開啟退款討論串                                                     |
| `/purchase booster`  | 購買懲罰加倍卡（等級 2–9 + 懲罰內容），公告於水星幣頻道                        |
| `/purchase overtime` | 購買加班台時數（小時 + 留言），每小時 1000 水星幣                              |
| `/vote nominate`     | 提名投票選項                                                                   |
| `/vote revoke`       | 撤回提名                                                                       |
| `/vote deadline`     | 設定投票截止時間                                                               |
| `/vote conclude`     | 結算投票結果                                                                   |
| `/vote clear`        | 清除投票資料                                                                   |
| `/anonymous create`  | （管理）在目前頻道放置常駐的「匿名發言」按鈕；記錄與揭露由 guardian 機器人處理 |

> `/link` 有 2 小時的使用冷卻。YouTube 聊天室也支援文字指令 `/purchase booster <等級> <內容>`，由監聽器直接處理。

---

## 資料庫結構

Schema 由 `src/database/migration/` 中的 **15 個已套用遷移**（v1 → v15）管理；啟動時比對 `PRAGMA user_version`，自動執行尚未套用的版本。遷移 015（`015_anonymous_guardian.sql`）把匿名發言從工作階段託管改為每則訊息一份 guardian 密文。連線已開啟 `PRAGMA foreign_keys=ON`，但目前沒有實際的 FOREIGN KEY 宣告。

### user（使用者與水星幣）

| 欄位         | 型別     | 限制                      | 說明                          |
| ------------ | -------- | ------------------------- | ----------------------------- |
| `id`         | INTEGER  | PRIMARY KEY AUTOINCREMENT | 主鍵                          |
| `youtube`    | TEXT     | UNIQUE, NOT NULL          | YouTube 頻道 ID（主要查詢鍵） |
| `discord`    | BIGINT   | UNIQUE, nullable          | Discord 使用者 ID             |
| `display`    | TEXT     | NOT NULL                  | 顯示名稱                      |
| `coin`       | INTEGER  | NOT NULL                  | 水星幣餘額                    |
| `updated_at` | DATETIME | NOT NULL                  | 最後更新時間                  |

### video（VOD 檔案庫）

| 欄位       | 型別    | 限制                   | 說明               |
| ---------- | ------- | ---------------------- | ------------------ |
| `id`       | INTEGER | PRIMARY KEY            | 主鍵               |
| `date`     | DATE    | NOT NULL               | 直播日期           |
| `link`     | TEXT    | NOT NULL, UNIQUE INDEX | YouTube 影片 ID    |
| `title`    | TEXT    | NOT NULL               | 影片標題           |
| `tags`     | TEXT    | NOT NULL               | 標籤 JSON 陣列     |
| `duration` | TEXT    | NOT NULL               | 時長（`HH:MM:SS`） |

### penalty（懲罰追蹤）

| 欄位      | 型別    | 限制        | 說明                                    |
| --------- | ------- | ----------- | --------------------------------------- |
| `id`      | INTEGER | PRIMARY KEY | 主鍵                                    |
| `date`    | DATE    | NOT NULL    | 排定日期                                |
| `name`    | TEXT    | NOT NULL    | 懲罰名稱                                |
| `detail`  | TEXT    | NOT NULL    | 細節內容（HTML）                        |
| `state`   | INTEGER | NOT NULL    | 狀態碼 0–4（見上方狀態表）              |
| `history` | TEXT    | NOT NULL    | 歷史紀錄 JSON（每項為 `[state, date]`） |

### image（上傳圖片）

| 欄位   | 型別    | 限制             | 說明                          |
| ------ | ------- | ---------------- | ----------------------------- |
| `id`   | INTEGER | PRIMARY KEY      | 主鍵                          |
| `name` | TEXT    | NOT NULL, UNIQUE | UUIDv5 檔名（由內容雜湊產生） |
| `data` | BLOB    | NOT NULL, UNIQUE | 原始圖片位元組                |
| `mime` | TEXT    | NOT NULL         | MIME 型別（例如 `image/png`） |

### config（系統設定鍵值）

| 欄位   | 型別    | 限制        | 說明           |
| ------ | ------- | ----------- | -------------- |
| `id`   | INTEGER | PRIMARY KEY | 設定鍵（數值） |
| `text` | TEXT    | NOT NULL    | 設定值         |

| 鍵值 | 名稱                       | 用途                                                                             |
| ---- | -------------------------- | -------------------------------------------------------------------------------- |
| 0    | `ChannelPenalty`           | 懲罰公告 Discord 頻道 ID                                                         |
| 1    | `ChannelCoin`              | 水星幣公告 Discord 頻道 ID                                                       |
| 2    | `ChannelVote`              | 投票 Discord 頻道 ID                                                             |
| 3    | `MessageVote`              | 投票訊息 ID                                                                      |
| 4    | `YoutubeChannelId`         | 監聽的 YouTube 頻道 ID                                                           |
| 5    | `ChannelAnonymousEnvelope` | 匿名信封頻道 ID（key：`channel_anonymous_envelope`，A 傳給 guardian 的私密頻道） |

### anonymous_message（A）與 guardian_message（B）

匿名發言橫跨兩個資料庫：水星樂園主機的 `data/sqlite.db` 只保存公開訊息與加密後的密文；Oreki 主機的 `data/guardian.db` 由 `anonymous_guardian` 管理，保存同一批密文、記錄訊息與揭露狀態。作者 UID 只以 age 密文形式存在，兩邊都沒有明文；A 的 `author_hash` 是 `HMAC-SHA256(per-process key, "anonymous-author-v1" || uid)` 的 hex，同一程序內同一作者會得到相同雜湊，程序重啟後金鑰不同、雜湊也不同。遷移 015 移除了 `anonymous_session` 與舊的工作階段欄位，改為每則訊息一份 guardian 密文；匿名編號序列保留。

#### anonymous_message（A，`data/sqlite.db`）

| 欄位                   | 型別    | 限制                        | 說明                               |
| ---------------------- | ------- | --------------------------- | ---------------------------------- |
| `id`                   | INTEGER | PRIMARY KEY AUTOINCREMENT   | 匿名編號（會延續舊表最大 id）      |
| `author_hash`          | TEXT    | NOT NULL                    | 作者 UID 的 HMAC-SHA256 hex        |
| `content`              | TEXT    | NOT NULL                    | 訊息內容                           |
| `image_url`            | TEXT    | nullable                    | 選填圖片 URL                       |
| `guild_id`             | INTEGER | NOT NULL                    | Discord 伺服器 ID                  |
| `public_channel_id`    | INTEGER | NOT NULL                    | 公開匿名訊息所在頻道               |
| `public_message_id`    | INTEGER | UNIQUE, nullable            | 公開匿名訊息 ID                    |
| `created_at`           | TEXT    | NOT NULL                    | 發送時間（RFC3339）                |
| `guardian_ciphertext`  | BLOB    | nullable                    | 以 guardian 公鑰加密的作者 payload |
| `guardian_status`      | TEXT    | NOT NULL, DEFAULT 'pending' | `pending`／`sending`／`sent`       |
| `guardian_envelope_id` | INTEGER | nullable                    | 信封訊息 ID（送出後填入）          |
| `guardian_sent_at`     | TEXT    | nullable                    | 信封送出時間                       |
| `guardian_attempt_at`  | TEXT    | nullable                    | 最後一次嘗試送出時間               |

#### guardian_message（B，`data/guardian.db`）

| 欄位                    | 型別    | 限制             | 說明                        |
| ----------------------- | ------- | ---------------- | --------------------------- |
| `anonymous_id`          | INTEGER | PRIMARY KEY      | 匿名編號（沿用 A 的編號）   |
| `public_message_id`     | INTEGER | NOT NULL, UNIQUE | 公開匿名訊息 ID             |
| `guild_id`              | INTEGER | NOT NULL         | Discord 伺服器 ID           |
| `public_channel_id`     | INTEGER | NOT NULL         | 公開頻道 ID                 |
| `content`               | TEXT    | NOT NULL         | 訊息內容                    |
| `image_url`             | TEXT    | nullable         | 選填圖片 URL                |
| `author_hash`           | TEXT    | NOT NULL         | 作者雜湊（僅供比對）        |
| `ciphertext`            | BLOB    | NOT NULL         | age 密文                    |
| `envelope_message_id`   | INTEGER | NOT NULL, UNIQUE | 信封訊息 ID（去重與續掃用） |
| `created_at`            | TEXT    | NOT NULL         | 發送時間（RFC3339）         |
| `record_log_message_id` | INTEGER | nullable         | 記錄頻道中的紀錄訊息 ID     |
| `revealed_at`           | TEXT    | nullable         | 揭露時間；NULL 表示尚未揭露 |
| `revealed_by`           | INTEGER | nullable         | 揭露者 Discord UID（惡靈）  |

> 舊的 `anonymous(id, author, updated_at)` 表在 v14 被刪除，歷史作者 UID 一併清除。
> 匿名編號會從舊表最大 id 接續，避免與舊訊息編號重複。目前沒有任何 web API 會回傳匿名作者。

---

## 水星幣經濟

水星幣由 YouTube 直播聊天室的文字訊息即時累積。只有 `textMessageEvent` 會計幣：

| 規則             | 一般觀眾 | 頻道會員（贊助者） |
| ---------------- | -------- | ------------------ |
| 每則聊天室訊息   | 1 幣     | 2 幣               |
| 每日首則訊息獎勵 | 10 幣    | 20 幣              |
| 每日計幣上限     | 50 幣    | 100 幣             |

- 每位觀眾每 30 秒最多計入一則訊息。
- 每日額度在跨日後重置。

### 懲罰加倍卡（Booster）

加倍卡是**轉盤懲罰的加倍憑證**，不是聊天室計幣倍率。購買後機器人會在 `ChannelCoin` 頻道公告「懲罰加倍」，由管理員在轉盤上依公告內容調整 `名稱x權重`。

| 等級 | 成本（水星幣） |
| ---- | -------------- |
| 2    | 50             |
| 3    | 100            |
| 4    | 200            |
| 5    | 400            |
| 6    | 800            |
| 7    | 1,600          |
| 8    | 3,200          |
| 9    | 6,400          |

- 購買後 72 小時內可依 Discord 退款流程申請退款。

### 加班台時數

- 每小時 **1000 水星幣**（未滿一小時無條件進位）。
- `Discord /purchase overtime <hours> <content>` 會扣除水星幣並在 `ChannelCoin` 公告時數卡。
- 購買後 72 小時內可依退款流程申請退款。

> 購買管道：Discord 的 `/purchase booster` 與 `/purchase overtime`；YouTube 聊天室另外支援文字指令 `/purchase booster <等級> <內容>`。

---

## 身分驗證

本專案使用輕量自訂認證，沒有第三方 OAuth：

1. 管理員在 Discord 執行 `/auth`，機器人產生 **8 碼大寫英數驗證碼**（30 分鐘有效、單次使用）。
2. 前端在登入視窗輸入驗證碼，並附上從 `api.ipify.org` 取得的客戶端 IP，呼叫 `POST /api/auth/login`。
3. 後端驗證成功後，以 **HMAC-SHA256** 簽發有效期 1 小時的 JWT。
4. 前端將 token 存入 `localStorage`；`Login.vue` 每 10 分鐘呼叫 `POST /api/auth/tick` 續期。
5. axios 攔截器會替非白名單請求加上 `Authorization: Bearer <token>`。

> JWT 簽署金鑰在每次伺服器啟動時隨機產生。伺服器重啟後所有既有 session 立即失效，管理員必須重新登入。這是刻意的設計，避免永久管理員 session。

管理員身分由 `data/config.json` 的 `discord.admin` 陣列決定；後端解碼 JWT 後比對 Discord 使用者 ID。

---

## 本地開發

### 前置需求

- **Rust**：edition 2024，stable toolchain
- **cargo-dotenv**：`cargo install cargo-dotenv`（`cargo dev` 用它載入 `.env`）
- **Node.js** 20+ 與 npm
- SQLite 由 `rusqlite` 的 bundled feature 提供，無需另外安裝

### 環境變數

在專案根目錄建立 `.env`（已列入 `.gitignore`）：

| 變數            | 說明                                              |
| --------------- | ------------------------------------------------- |
| `DISCORD_TOKEN` | Discord Bot Token                                 |
| `YOUTUBE_TOKEN` | YouTube OAuth 用戶端密鑰 JSON（Device Flow 使用） |
| `AUDIT_LOG_DIR` | 稽核日誌目錄；預設為相對於工作目錄的 `logs`       |

`cargo dev` 會透過 `cargo-dotenv` 自動載入根目錄的 `.env`；直接跑 `cargo run` 不會讀取 `.env`，需要先把變數匯出到環境。

### 設定檔

`data/config.json`：管理員 Discord 使用者 ID 清單，以及匿名 guardian 的 age 公鑰。

```json
{
    "discord": {
        "admin": ["你的Discord使用者ID"],
        "anonymous_guardian_pubkey": "age1..."
    }
}
```

其他執行期檔案：

- `data/sqlite.db`：SQLite 資料庫（WAL 模式）
- `data/youtube.secret`：Device Flow 取得的 OAuth token（首次啟動後產生）
- `logs/`：稽核日誌（每日依分類分檔，可用 `AUDIT_LOG_DIR` 覆寫）

> `anonymous_guardian_pubkey` 未設定時，匿名發言功能會停用（`/anonymous create` 與 Modal 會提示尚未設定）。Oreki 主機另有 `data/guardian.json`、`data/guardian.key` 與 `data/guardian.db`，不屬於本專案的 `data/` 備份範圍（見[匿名 Guardian](#匿名-guardianoreki-主機)）。

> 首次啟動 YouTube 監聽器時，若 `data/youtube.secret` 不存在，機器人會私訊第一位管理員 Device Flow 驗證碼，完成授權後才會開始監聽。

### 啟動

終端機一（後端）：

```sh
cargo dev
# 載入 .env 並監聽 0.0.0.0:8080（等價於 cargo dotenv -e .env -- run）
# 若已自行匯出環境變數，也可以直接用 cargo run
```

終端機二（前端）：

```sh
npm install
npm run dev
# Vite dev server：http://localhost:5173
```

開發時前端 API 會指向 `http://127.0.0.1:8080`（`web/composables/utils.ts` 的 `BASE_URL`）；CORS 已允許 `localhost:5173`。

### 建置與格式化

```sh
# 前端
npm run build          # 輸出至 dist/
npm run preview        # 預覽建置產物

# 後端
cargo build --release  # 輸出至 target/release/mercury_land

# 格式化
cargo fmt
npm run format         # Prettier（tabWidth 4）
```

---

## 測試

### 後端

- 使用各模組內的 `#[cfg(test)]` 單元測試。
- 執行 `cargo test`。
- 測試涵蓋資料庫遷移（從空白資料庫遷移到 v15、跳過已是最新版本、拒絕未來版本）、水星幣規則、JWT 驗證、設定存取、YouTube 直播 ID 解析，以及匿名 age 加解密往返與 guardian 信封去重／揭露冪等。

### 前端

- 使用 **Vitest 4 + jsdom**；測試檔位於 `web/composables/tests/`，與 composable 放在同一專案內。
- `web/test/setup.ts` 會 mock `vuestic-ui` 的 `useToast`，避免 composable 測試需要完整的 Vue 插件環境。

```sh
npm test           # 單次執行
npm run test:watch # 監看模式
npx vue-tsc --noEmit
npm run format:check
```

目前共有 **9 個測試檔、94 個測試**。

> `check.yml` 目前執行 Rust 測試、格式檢查、前端型別檢查與建置；**尚未**執行 `npm test`。送出 PR 前請在本機手動跑一次。

---

## CI/CD

`.github/workflows/` 包含三個 workflow。

### check.yml（Pull Request）

依變更路徑啟動對應工作：

| 工作    | 內容                                                                      |
| ------- | ------------------------------------------------------------------------- |
| Rust    | `cargo fmt --all -- --check`、`cargo test`                                |
| Docker  | 以 PR 的 secrets 作為 build args 建置 Docker 映像                         |
| Vue.js  | `npm ci`、`npm run format:check`、`npx vue-tsc --noEmit`、`npm run build` |
| Version | 比對 `Cargo.toml` 與 `package.json` 的版本是否一致                        |

路徑過濾：Rust 變更觸發 Rust 工作；`Dockerfile`／compose 變更觸發 Docker；`web/**`、`public/**`、前端設定檔變更觸發 Vue.js；版本檔變更觸發 Version。

### publish.yml（前端部署）

推送至 `main` 時：

1. `npm ci`
2. `npx vue-tsc --noEmit`
3. `npm run build`
4. `wrangler pages deploy dist --project-name=mercuryland` 部署至 **Cloudflare Pages**

僅在非 fork 的儲存庫執行。

### build.yml（後端部署）

推送至 `main` 且 `Cargo.toml` 的版本行有變更時：

1. Docker 多階段建置（`rust:alpine` → `scratch`）
2. `docker save` 匯出映像檔
3. 透過 **cloudflared SSH 隧道**上傳至遠端伺服器
4. 遠端執行 `docker load` 並重啟 compose 服務

---

## 部署

### 前端

- `https://mercuryland.pp.ua`，由 `publish.yml` 部署至 Cloudflare Pages。
- `BASE_URL` 在 production 指向 `https://api.mercuryland.pp.ua`。

### 後端

- Dockerfile 使用 `rust:alpine` 編譯靜態 musl 二進位，再放入 `scratch` 映像。
- 容器工作目錄為 `/mercury`，對外暴露 `8080`。
- 建置時以 `--build-arg` 注入 `DISCORD_TOKEN` 與 `YOUTUBE_TOKEN`。
- `data/`（SQLite、`config.json`、`youtube.secret`）需在部署端持久化掛載。
- `api.mercuryland.pp.ua` 經 Cloudflare Tunnel 反向代理至容器。
- 部署由 `build.yml` 自動化（cloudflared SSH + `docker load` + 遠端重啟腳本）。

### 匿名 Guardian（Oreki 主機）

匿名發言需要第二個 Discord 應用程式（bot B，`anonymous_guardian`）。它與主服務分開部署，持有 age 解密私鑰；主服務（A）只有公鑰。

1. **產生金鑰**（Oreki 主機）：

    ```sh
    cargo run --bin anonymous_guardian -- keygen
    # 建置後也可直接執行 target/release/anonymous_guardian keygen
    ```

    會在 `data/guardian.key` 產生權限 `0600` 的 age X25519 私鑰，並印出公鑰（`age1...`）。私鑰也可改用環境變數 `ANONYMOUS_GUARDIAN_IDENTITY` 提供；`keygen` 在檔案已存在時只會印出對應公鑰。

2. **A 的公鑰設定**：把公鑰填入 A 的 `data/config.json` 的 `discord.anonymous_guardian_pubkey`。A 啟動時會在日誌印出同一把公鑰，可離線核對指紋。

3. **B 的 `data/guardian.json`**：

    ```json
    {
        "token": "B 的 Discord bot token",
        "envelope_channel": 0,
        "record_channel": 0,
        "revealer": 0,
        "a_bot_id": 0,
        "guild_id": 0
    }
    ```

    | 欄位               | 說明                                                              |
    | ------------------ | ----------------------------------------------------------------- |
    | `token`            | B 的 Discord bot token；可改用環境變數 `ANONYMOUS_GUARDIAN_TOKEN` |
    | `envelope_channel` | 信封頻道 ID                                                       |
    | `record_channel`   | 記錄頻道 ID                                                       |
    | `revealer`         | 惡靈的 Discord 使用者 ID（唯一可揭露者）                          |
    | `a_bot_id`         | A 的 Discord bot 使用者 ID（只處理 A 送出的信封）                 |
    | `guild_id`         | 選填；設定後會拒絕其他伺服器的信封                                |
    | `database`         | 選填；B 的 SQLite 路徑，預設 `data/guardian.db`                   |
    | `identity_file`    | 選填；私鑰路徑，預設 `data/guardian.key`                          |

4. **A 的信封頻道設定**：管理設定頁「頻道與訊息 → 匿名信封頻道」會寫入 `config` 表 id 5（`channel_anonymous_envelope`），值為信封頻道 ID。

5. **Discord 權限與 intent**：B 是另一個 Discord 應用程式，需邀請進同一個伺服器，並在 Discord 開發者後台啟用 **MESSAGE_CONTENT** 特權 intent（B 需要讀取信封內容）。B 在信封頻道需要「檢視頻道、讀取訊息歷史、新增反應」；在記錄頻道需要「檢視頻道、傳送訊息、嵌入連結、讀取訊息歷史」。A 在信封頻道需要「檢視頻道、傳送訊息、附加檔案」；在公開匿名頻道需要「傳送訊息、嵌入連結」。

6. **頻道成員**：信封頻道只有 A 與 B（可選惡靈）；記錄頻道只有 B 與惡靈，A 不在其中。A 的 token 即使外洩也讀不到記錄頻道。

7. **信任模型與已知限制**：
    - A 在提交當下必然看得到 UID；被改造的 A 或其主機 root 可在加密前記錄。guardian 只保護「之後被保存的資料」不被 A 翻查，前提是 A 執行的 binary 誠實（開源可審查；可重現建置會更強）。
    - 洩漏 A 的 bot token 可劫持 gateway 並收到未來 Modal 提交（含即時 UID）；B 無法阻止，請保護並輪替 A 的 token。
    - 惡意 A 可替換 B 的公鑰或加密錯誤的 UID（構陷）；B 無法驗證明文是否誠實。請以指紋釘選／核對 B 的公鑰，並信任 A 的 binary。
    - Oreki 持有 B 的私鑰，可批次解密所有已保存的密文；本設計約束的是 A 的主機，不是 Oreki。若也要約束 Oreki，需改用中立第三方或 2-of-2 門檻。
    - `data/guardian.key` 與 `data/guardian.db` 是新的重點保管與備份對象；金鑰洩漏即代表過去與未來訊息都可解密。單獨取得 B 的 bot token 無法解密。
    - 可用性：B 離線時記錄與揭露會延遲，A 會重試信封；B 的資料庫遺失時，信封頻道仍保有密文，重建 B 後可掃描補回。
    - 流量分析（時間、活躍度、文風）不在防護範圍。

---

## 稽核紀錄（Audit Log）

管理員與機器人的重要寫入操作都會寫入稽核日誌，方便事後追查誰在何時改了什麼。稽核是旁路行為：寫入失敗只會記錄錯誤，**不會讓業務操作失敗**。

### 部署與路徑

- 容器內目錄由環境變數 `AUDIT_LOG_DIR` 指定；預設為相對於容器工作目錄 `/mercury` 的 `logs`。
- 正式部署建議把主機的 `/home/champsing/custom_apps/mercury/logs` 掛載到容器的 `/mercury/logs`。
- 建立主機目錄（Docker 映像預設以 root 身分執行，該目錄必須可寫）：

```sh
mkdir -p /home/champsing/custom_apps/mercury/logs
```

compose 片段：

<!-- prettier-ignore -->
```yaml
    environment:
      - DISCORD_TOKEN=${DISCORD_TOKEN}
      - YOUTUBE_TOKEN=${YOUTUBE_TOKEN}
      - AUDIT_LOG_DIR=/mercury/logs
    volumes:
      - /home/champsing/custom_apps/mercury/data:/mercury/data
      - /home/champsing/custom_apps/mercury/logs:/mercury/logs
```

### 檔案格式

- 檔名：`logs/{category}-YYYY-MM-DD.log`；日期以 UTC+8 跨日切換。
- 主機端若把舊檔壓縮為 `.log.gz`，稽核檢視器會自動解壓讀取。
- 每行一個 UTF-8 JSON 物件（JSON Lines），時間為含毫秒的 RFC3339，時區固定 `+08:00`。
- 範例（未使用的欄位會是 `null`）：

<!-- prettier-ignore -->
```json
{"schema":1,"time":"2026-11-30T21:03:21.123+08:00","category":"penalty","actor":{"kind":"admin","id":"000000000000000000"},"action":"penalty.insert","target":{"table":"penalty","id":"42"},"before":null,"after":{"id":42,"date":"2026-12-01","name":"喝水","detail":"<p>喝水 3000ml</p>","state":0,"history":[]},"amount":null,"balance":null,"source":"web:/api/penalty/insert","extra":null}
```

| 欄位                     | 說明                                                      |
| ------------------------ | --------------------------------------------------------- |
| `schema`                 | 格式版本，目前為 `1`                                      |
| `time`                   | UTC+8 的 RFC3339 時間（含毫秒）                           |
| `category`               | 分類，同時決定檔名                                        |
| `actor.kind`／`actor.id` | 操作者類型與識別碼                                        |
| `action`                 | 動作名稱（見下表）                                        |
| `target`                 | 受影響的資料表與 id                                       |
| `before`／`after`        | 變更前後的資料（已消毒）                                  |
| `amount`／`balance`      | 水星幣異動量與異動後餘額                                  |
| `source`                 | 來源，例如 `web:/api/penalty/insert`、`youtube:live_chat` |
| `extra`                  | 其他補充資訊                                              |

### 分類與動作

| 分類        | 動作                                                                                                                                          | 保留期限 |
| ----------- | --------------------------------------------------------------------------------------------------------------------------------------------- | -------- |
| `auth`      | `auth.code_issued`、`auth.login`、`auth.login_failed`、`auth.logout`                                                                          | 3 個月   |
| `anonymous` | `anonymous.message.create`、`anonymous.envelope.sent`、`anonymous.envelope.failed`、`anonymous.envelope.received`、`anonymous.message.reveal` | 6 個月   |
| `penalty`   | `penalty.insert`、`penalty.update`、`penalty.update_detail`、`penalty.update_history`、`penalty.delete`                                       | 永久     |
| `video`     | `video.insert`、`video.update`、`video.delete`、`video.upload_summary`                                                                        | 永久     |
| `image`     | `image.upload`                                                                                                                                | 永久     |
| `setting`   | `setting.config_set`                                                                                                                          | 永久     |
| `wheel`     | `wheel.submit`                                                                                                                                | 6 個月   |
| `coin`      | `coin.earn`、`coin.adjust`、`coin.purchase_booster`、`coin.purchase_overtime`                                                                 | 6 個月   |
| `user`      | `user.link`、`user.unlink`                                                                                                                    | 永久     |
| `vote`      | `vote.message_id_set`                                                                                                                         | 永久     |

### 操作者類型

| `actor.kind` | 說明                                             |
| ------------ | ------------------------------------------------ |
| `admin`      | Web JWT 管理員，`id` 為 Discord 使用者 ID        |
| `discord`    | Discord 斜線指令                                 |
| `youtube`    | YouTube 直播聊天室                               |
| `system`     | 系統自動行為                                     |
| `anonymous`  | 未帶有效 token 的 web 請求（僅記錄可取得的部分） |

> `actor.kind` 的 `anonymous` 與匿名發言功能無關：前者只是未帶 token 的 web 請求。匿名發言事件以分類 `anonymous` 記錄，由兩台主機各自寫入本機 `logs/`：A 寫 `anonymous.message.create`、`anonymous.envelope.sent`、`anonymous.envelope.failed`，B 寫 `anonymous.envelope.received`、`anonymous.message.reveal`。`message.create` 與 `envelope.received` 不含作者 UID、暱稱或顯示名稱；只有 Oreki 主機上的 `message.reveal` 會包含作者 UID、handle 與顯示名稱。

### 隱私與消毒

- 不記錄圖片 BLOB、JWT 或明文的驗證碼。
- 超過 32 KiB 的字串會替換為 `{"truncated":true,"len":…,"sha256":…,"preview":…}`。
- `data`、`token`、`secret`、`authorization` 等金鑰（不分大小寫、遞迴）會整個移除。
- 登入 IP 屬於個人資料，請依隱私權政策妥善保存與存取。

### 失敗與保存

- 稽核寫入失敗只會在一般日誌記錄錯誤，業務操作照常完成。
- 若日誌目錄無法建立／寫入，啟動時會記錄錯誤並停用稽核，服務仍可運作。
- 稽核日誌的保留由應用程式依分類管理：啟動時與每隔 24 小時會刪除超過保存期限的 `{category}-YYYY-MM-DD.log`／`.log.gz`。`auth` 保留 3 個月，`anonymous`、`coin` 與 `wheel` 保留 6 個月，其餘分類永久保存（見上方分類表）。
- 主機端備份腳本若仍會刪除稽核日誌，請移除該段刪除邏輯；gzip 壓縮可以保留，應用程式會直接讀取 `.log.gz`。否則永久保存的分類仍會被主機腳本刪掉。該腳本含有 R2 憑證，刻意不納入此儲存庫，也不會被同步到 R2。

### 登入與登出

- Web JWT 目前帶有 Discord 使用者 ID（`discord_id`），管理員身分直接取自 token。
- `POST /api/auth/logout` 會在記憶體中撤銷 token 並寫入 `auth.logout`；撤銷表在伺服器重啟後清空。
- 直接關閉分頁或 token 自然到期**不會**產生登出稽核紀錄。

### 與 R2 備份的關係

- 既有的 `r2_backup.sh` 只快照 `data/sqlite.db`；稽核日誌預設留在主機本機，不會進入資料庫備份。
- 主機端備份腳本（含 R2 憑證）不在此儲存庫中；只有資料庫快照會同步到 R2。稽核日誌的保留策略改由應用程式負責，請勿再讓該腳本刪除日誌。
- 若要長期歸檔，請在清理前把日誌同步到**另一個 R2 前綴**，並在該前綴設定生命週期規則。
- 不要把日誌加入 `/api/setting/backup` 的下載內容。

---

## 專案結構

```
mercuryland/
├── web/                              # Vue 3 前端
│   ├── main.ts                       # 應用程式進入點（Vuestic、router、全域樣式）
│   ├── router.ts                     # 11 個頁面路由、/setting → /settings 重新導向、1 個 404 catch-all
│   ├── App.vue                       # 導覽列、登入、footer 與 router-view
│   ├── Leaderboard.vue               # 水星排行（前 50 名、前三名頒獎台）
│   ├── NotFound.vue                  # 404 頁面
│   ├── SortMenu.vue                  # 共用排序選單
│   ├── ViewModeToggle.vue            # 卡片／表格檢視切換
│   ├── ViewportHeight.vue            # 讓列表貼合可視高度的輔助元件
│   ├── components/
│   │   ├── welcome/                  # 歡迎頁五張投影片與動畫
│   │   ├── server/                   # Server／Join／Law／NewLaw／Archive
│   │   ├── vod/                      # VOD 頁、列表、新增／編輯、時數計算
│   │   ├── penalty/                  # 懲罰頁、列表、詳情、時間軸、編輯器
│   │   │   └── tabs/                 # 列表最新懲罰／統計／圖表／圖例分頁
│   │   ├── wheel/                    # 幸運轉盤與 Spinner
│   │   ├── setting/                  # 設定頁、SettingCard、稽核紀錄頁（Audit）
│   │   ├── login/                    # 管理員登入／登出
│   │   ├── contact/                  # 聯絡我們
│   │   └── law/                      # 服務條款、隱私權政策
│   ├── composables/                  # axios、authState、penalty、vod、storage、viewMode 等
│   │   └── tests/                    # composable 的 Vitest 測試
│   ├── assets/data/                  # 靜態 JSON（法規、地圖、排程、伺服器資訊等）
│   │   └── penalty_history/          # 懲罰歷史資料（history／latest／calc_history）
│   └── test/setup.ts                 # Vitest setup（mock useToast）
├── src/                              # Rust 後端
│   ├── main.rs                       # 主服務：三個 tokio 任務的入口
│   ├── bin/
│   │   └── anonymous_guardian.rs     # guardian bot 的獨立 binary（keygen 或執行）
│   ├── lib.rs                        # 模組宣告
│   ├── config.rs                     # .env、data/config.json、驗證碼狀態
│   ├── error.rs                      # ServerError
│   ├── audit.rs                      # JSONL 稽核日誌寫入器（每日依分類分檔）
│   ├── anonymous.rs                  # A 端：age 信封、作者雜湊與信封重試
│   ├── guardian/                     # B 端：guardian bot（信封收件、記錄、💀 揭露）
│   │   └── mod.rs                    # guardian 設定、SQLite、event handler 與 keygen
│   ├── webpage/                      # actix-web API
│   │   ├── mod.rs                    # 26 條路由註冊、CORS
│   │   ├── auth/                     # login、tick、JWT 驗證
│   │   ├── wheel/                    # submit（update.rs 未編譯）
│   │   ├── video/                    # VOD CRUD、metadata、批次上傳
│   │   ├── penalty/                  # 懲罰 CRUD、詳情、歷史
│   │   ├── leaderboard/              # 排行榜
│   │   ├── setting/                  # 設定讀寫、資料庫備份
│   │   ├── image/                    # 圖片上傳與讀取
│   │   └── ping.rs                   # 健康檢查
│   ├── discord/                      # poise/serenity 指令與事件處理
│   │   └── anonymous.rs              # 匿名按鈕、Modal、公開訊息與信封投遞（A 不處理反應）
│   ├── youtube/                      # 直播偵測與聊天室監聽
│   ├── coin/                         # 水星幣規則與聊天室指令
│   └── database/                     # SQLite 存取層
│       ├── anonymous.rs              # 匿名訊息資料表（密文與 guardian 狀態）
│       └── migration/                # v1 → v15 的 15 個已套用遷移（014 刪除舊表、015 改為 guardian）
├── styles/                           # style.css、va-modal-glass.css、welcome-animations.css
├── public/                           # 圖示、歡迎頁圖片、音效、Google 驗證與 .well-known
├── data/                             # 執行期資料（sqlite.db、config.json、youtube.secret；guardian 檔案在 Oreki 主機）
├── logs/                             # 稽核日誌（執行期產生，預設 logs/，不進版控）
├── scripts/                          # 懲罰歷史整理（calc_history.py、read_history.py）
├── insert_latest.py                  # 一次性資料匯入輔助腳本
├── .github/workflows/                # check.yml、publish.yml、build.yml
├── Dockerfile
├── Cargo.toml / Cargo.lock
├── package.json / package-lock.json
├── vite.config.ts / vitest.config.ts
├── tailwind.config.js / postcss.config.js
└── tsconfig.json / tsconfig.node.json
```

---

## 第三方整合

| 服務                    | 用途                                                         |
| ----------------------- | ------------------------------------------------------------ |
| **Discord**             | 機器人、斜線指令、驗證碼登入、公告、匿名發言與退款流程       |
| **YouTube Data API v3** | 直播偵測、聊天室訊息讀取（60 秒輪詢）、OAuth 2.0 Device Flow |
| **YouTube 直播頁面**    | 由 `/channel/{id}/live` 的 HTML 解析直播 video ID            |
| **Cloudflare Pages**    | 前端靜態託管與自動部署                                       |
| **Cloudflare Tunnel**   | 後端 SSH 部署隧道與 `api.mercuryland.pp.ua` 反向代理         |
| **Google Fonts**        | Source Sans Pro、Playfair Display、Material Icons            |
| **api.ipify.org**       | 登入時取得客戶端 IP，供後端記錄登入來源                      |

---

## 開發者備註

以下是目前程式碼中已知、但尚未影響主要流程的落差：

- 匿名發言是雙機器人架構：A（`src/anonymous.rs`）在提交當下必然看得到 UID，以 guardian 公鑰加密後才寫入資料庫，並把信封送到私有頻道；B（`src/guardian/`、`src/bin/anonymous_guardian.rs`）保存密文，只在 Oreki 按下 💀 時解密。已知限制：
    - 被改造的 A 或其主機 root 可在加密前記錄 UID；guardian 只保護已保存的歷史資料不被 A 之後翻查，前提是 A 的 binary 誠實。
    - 洩漏的 A bot token 可劫持 gateway，取得未來提交的即時 UID；請保護並輪替 token。
    - 惡意 A 可替換 B 的公鑰或加密錯誤的 UID（構陷），B 無法驗證明文真偽；請以指紋核對公鑰並信任 A 的 binary。
    - Oreki 持有 B 的私鑰，可批次解密所有密文；本設計約束的是 A 的主機，不是 Oreki。若也要約束 Oreki，需改用中立第三方或 2-of-2 門檻。
    - `data/guardian.key` 與 `data/guardian.db` 是新的重點保管對象；金鑰洩漏即代表所有訊息可被解密。單獨取得 B 的 bot token 無法解密。
    - B 離線時記錄與揭露會延遲，A 會重試信封；B 的資料庫遺失時，信封頻道仍保有密文，可重建補回。
    - 流量分析（時間、活躍度、文風）不在防護範圍。
- 舊的 `GET /api/anonymous/list` 與設定頁匿名列表已移除，目前沒有任何 web API 會回傳匿名作者。
- v1 曾建立 `wheel` 資料表；目前的轉盤流程只使用 `/api/wheel/submit`。`src/webpage/wheel/update.rs` 未被 `wheel/mod.rs` 宣告編譯，`011_drop_wheel_table.sql` 也未列入遷移鏈。
- `check.yml` 尚未執行 Vitest；前端測試需在本機以 `npm test` 執行。

---

## 常見問題

### 水星幣怎麼取得？

在 YouTube 直播聊天室發送文字訊息即可自動獲得。一般觀眾每則 1 幣、每日首則 10 幣、每日上限 50 幣；頻道會員加倍。詳見[水星幣經濟](#水星幣經濟)。

### 為什麼伺服器重啟後需要重新登入？

JWT 簽署金鑰在每次啟動時隨機產生，重啟後所有既有 token 立即失效。這是刻意的安全設計，確保沒有永久管理員 session。

### 資料庫檔案在哪裡？

`data/sqlite.db`（WAL 模式，附帶 `-wal` 與 `-shm`）。可從管理設定下載備份，或直接以 `sqlite3` 查詢。

### 如何成為管理員？

將 Discord 使用者 ID 加入 `data/config.json` 的 `discord.admin` 陣列，重啟服務後生效；接著在 Discord 執行 `/auth` 取得登入驗證碼。

### 前端開發時 API 連不上？

確認後端已以 `cargo run` 啟動（8080 port）。開發時前端 `BASE_URL` 會指向 `http://127.0.0.1:8080`，CORS 也已允許 `localhost:5173`。

### 為什麼加水星幣的「加倍卡」沒有讓聊天室幣變多？

加倍卡是**轉盤懲罰**的加倍憑證，不是聊天室計幣倍率。聊天室計幣固定依[水星幣經濟](#水星幣經濟)的規則計算。

---

## 貢獻指南

1. Fork 專案並建立 feature branch。
2. 修改後執行格式化與測試：

    ```sh
    cargo fmt
    cargo test
    npm run format
    npm test
    npx vue-tsc --noEmit
    ```

3. 若變更涉及版本號，**同步更新** `Cargo.toml` 與 `package.json`（CI 會檢查一致性）。
4. 發起 Pull Request 至 `main`，CI 會執行 `check.yml`。

---

## 授權

本專案採用 [Apache License 2.0](./LICENSE) 釋出。

---

<p align="center">
  <a href="https://mercuryland.pp.ua">水星樂園地球分部</a>
  ·
  <a href="https://github.com/champsing/mercuryland">GitHub</a>
</p>
