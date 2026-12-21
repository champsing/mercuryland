# 水星樂園 Mercury Land

> 水星人的夢幻樂園 — 惡靈 Oreki（Mercury Man）粉絲社群官方網站

[![Version](https://img.shields.io/badge/version-2.29.0-blue)](https://github.com/champsing/mercuryland)
[![License](https://img.shields.io/badge/license-Apache%202.0-green)](./LICENSE)
[![Website](https://img.shields.io/badge/website-mercuryland.pp.ua-brightgreen)](https://mercuryland.pp.ua)
[![Check](https://github.com/champsing/mercuryland/actions/workflows/check.yml/badge.svg)](https://github.com/champsing/mercuryland/actions/workflows/check.yml)
[![Publish](https://github.com/champsing/mercuryland/actions/workflows/publish.yml/badge.svg)](https://github.com/champsing/mercuryland/actions/workflows/publish.yml)

---

## 專案簡介

水星樂園（又稱「水星樂園地球分部」）是為馬來西亞實況主**惡靈 Oreki**打造的粉絲社群網站。專案把 **VOD 直播隨選**、**直播懲罰追蹤**、**水星幣虛擬經濟**、**Discord 社群機器人**與 **YouTube 直播聊天室監聽**整合在同一個服務裡。

後端是一個 **Rust** 二進位檔（edition 2024），在 tokio 執行環境中並行運行三個任務：

1. **Web API**：actix-web，監聽 `0.0.0.0:8080`，提供 35 條已註冊的 `/v1` 路由。
2. **Discord 機器人**：poise / serenity，提供 9 個頂層斜線指令（含子指令共 18 個）。
3. **YouTube 監聽器**：每 60 秒檢查直播狀態，透過 YouTube Data API v3 讀取聊天室並即時計幣。授權方式為 Google OAuth2 授權碼流程 + 離線 refresh token（`data/youtube.secret`），由管理員在設定頁完成授權。

前端是 **Vue 3 + TypeScript** 製作的暗色系 SPA，使用 Vite 7、vue-router 4、Vuestic UI 與 Tailwind CSS。頁面涵蓋歡迎頁、水星伺服器、直播隨選、直播懲罰、幸運轉盤、水星排行、管理設定、聯絡我們與法務頁面。

### 功能亮點

- **歡迎頁** — 五張全螢幕投影片；桌面版以滾輪逐頁切換，手機版改為正常堆疊捲動。
- **水星伺服器** — 「加入伺服」、「法規與資料」、「地圖檔」三個分頁，集中社群規範與存檔。
- **直播隨選** — VOD 資料庫，支援日期／TAG 篩選、卡片／表格檢視、排序與直播時數計算。
- **直播懲罰** — 以「列表／統計／圖例」分頁呈現；統計頁可依狀態篩選清單、複製名稱並查看圖表。
- **幸運轉盤** — 以 `名稱x權重` 設定權重，抽出下一場懲罰；管理員可廣播結果至 Discord。
- **水星幣** — 由 YouTube 聊天室即時計幣，支援排行榜、加倍卡與加班台時數購買。
- **水星排行** — 水星幣前 50 名，前三名以頒獎台呈現。
- **管理設定** — 資料庫備份、Discord 頻道設定與匿名頻道紀錄。

---

## 目錄

- [專案架構](#專案架構)
- [技術棧](#技術棧)
- [功能總覽](#功能總覽)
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

[![mercuryland 系統架構圖](docs/architecture.svg)](docs/architecture.html)

> 點圖開完整 HTML 檢視。向量原檔是 `docs/architecture.svg`，由 `python3 docs/gen_architecture.py` 產生（版號、路由數、指令數、檔案數都從 repo 現況讀，改完程式碼重跑即可）。

- 三個任務由 `src/main.rs` 以 `tokio::spawn` 並行啟動（Web `webpage::run`、Discord `discord::run`、YouTube `youtube::run`），任一任務失敗會記錄錯誤並在 60 秒後重啟。
- 收到 Ctrl+C 時，Web 伺服器會停止接受新請求並優雅關機。
- 三個任務共用同一個 SQLite 連線池與 `data/` 執行期資料。

---

## 技術棧

前端 Vue 3 + TypeScript + Vite + Vuestic UI + Tailwind；後端 Rust + actix-web + SQLite（rusqlite）。完整版本與資料庫設定見下方展開頁。

<details>
<summary>完整技術棧與資料庫設定</summary>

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
| Web      | actix-web 4.22（actix-cors、actix-multipart）                               |
| 資料庫   | rusqlite 0.32（bundled SQLite）、r2d2 + r2d2_sqlite、sea-query 0.32         |
| Discord  | poise 0.6.1、serenity 0.12.4                                                |
| YouTube  | google-youtube3 6.0、yup_oauth2（authorized user refresh token）、reqwest   |
| 認證     | JWT（HMAC-SHA256）、hmac、sha2                                              |
| 執行環境 | tokio 1.44（multi-thread）                                                  |
| 其他     | chrono、uuid（v4/v5/v7）、regex、once_cell、itertools、tempfile、env_logger |

### 資料庫

| 項目     | 內容                                                          |
| -------- | ------------------------------------------------------------- |
| 引擎     | SQLite，單一檔案 `data/sqlite.db`                             |
| 連線設定 | `journal_mode=WAL`、`synchronous=NORMAL`、`busy_timeout=5000` |
| 連線池   | r2d2，最大 10 條連線；另有未關閉連線的除錯追蹤                |
| 版本管理 | `PRAGMA user_version`，目前 **v16**；依序套用 16 個遷移       |
| 約束     | 已開啟 `PRAGMA foreign_keys=ON`；目前尚無 FOREIGN KEY 宣告    |

</details>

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
- 新增時可輸入 YouTube 影片 ID，由 `/v1/video/metadata` 抓取標題、日期與時長。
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

<details>
<summary>懲罰技術細節</summary>

- 每次刪除都會把後續懲罰重新壓縮成連續 id，因此 id 會位移；前端不應跨變更快取 id，刪除或更新後必須重新載入清單（清單載入失敗而過期時，管理員的編輯按鈕會停用）。
- `GET /v1/penalty/list` 以 `?limit=&offset=` 分頁並回傳 `X-Total-Count`；每筆資料都含完整 `detail` 與 `history`，前端以每頁 500 筆在背景載入全部。

</details>

### 幸運轉盤（Wheel）

- 以文字框輸入選項，格式為 `名稱x權重`（例如 `喝水x3`）；未指定權重時視為 1。
- 轉盤使用加權隨機抽出結果；可鎖定左側待抽區、切換是否清除右側結果。
- 需要管理員登入才能將結果廣播到 Discord。
- `POST /v1/wheel/submit` 會依日期（UTC+8）建立懲罰資料，並將結果送到 `ChannelPenalty` 設定的頻道。
- 轉盤狀態保存在瀏覽器端，伺服器不保存輪盤設定。

### 水星幣（Mercury Coin）

- YouTube 監聽器每 60 秒確認直播，讀取聊天室文字訊息並即時計幣。
- 計幣規則、加倍卡與加班台時數詳見[水星幣經濟](#水星幣經濟)。
- 可透過 `/coin` 查詢餘額、`/link`／`/unlink` 連結或解除連結 YouTube 頻道。
- 排行榜頁面取水星幣前 50 名。

### 水星排行（Leaderboard）

- 依水星幣餘額由高到低排序，前三名以頒獎台呈現，其餘列為表格。
- 可手動重新整理；頁面顯示按讚暱稱、YouTube 頻道、水星幣與最後更新時間。

### 個人頁（`/profile`）

需登入。頁面分成四張卡片（桌機兩欄、交易記錄佔滿一列，手機單欄）：

- **身分**：Discord 頭像、名稱與管理員徽章（取自登入 JWT 的 claims）。
- **水星幣**：目前餘額（`GET /v1/profile/me` 讀 `user.coin`）與賺幣／花幣規則說明。
- **頻道綁定**：目前綁定的 YouTube 頻道（以資料庫為準）、綁定冷卻剩餘時間、「前往綁定頁」連結，以及「解除綁定」按鈕（`POST /v1/link/unlink`，與 Discord `/unlink` 同語意、不重置冷卻）。
- **交易記錄**：`GET /v1/profile/transactions` 分頁清單（每頁 20 筆、「載入更多」），顯示時間、行為標籤、金額（正綠負紅）與交易後餘額；資料來自 `coin_transaction` 表，記錄自 v2.28.0 起算。

### 管理設定（`/settings`）

僅在管理員登入後可操作。頁面改以玻璃質感的 `SettingCard` 卡片呈現，包含四張卡片：

| 卡片       | 功能                                                   |
| ---------- | ------------------------------------------------------ |
| 稽核紀錄   | 前往 `/settings/audit`，檢視管理員操作與系統寫入紀錄   |
| 資料庫備份 | 透過 SQLite Backup API 產生備份並下載                  |
| 頻道設定   | 讀寫 `config` 表中的五個 Discord／YouTube 設定值       |
| 匿名頻道   | **已停用**（設定頁保留灰色停用卡片；後端模組不再編譯） |

<details>
<summary>管理設定頁細節</summary>

管理設定頁使用新的玻璃卡片版面（`SettingCard`），在手機上會自動堆疊為單欄。桌面版維持三欄，稽核紀錄卡片位於頻道設定卡片的正下方。「稽核紀錄」卡片會開啟 `/settings/audit`（不在主導覽列中）；該頁提供日期區間、分類、Actor 與 Action 篩選，可展開單筆紀錄檢視變更前後的 JSON 內容，並以每次 100 筆分頁載入、「載入更多」續讀。Actor 欄位會依平台顯示頭像與名稱（Discord 帳號名稱或 YouTube 頻道名稱），並以 Discord／YouTube／管理員圖示標示來源；`actor.kind` 為 `system` 的紀錄不查頭像，改顯示終端機頭像與齒輪來源圖示，名稱為 `系統：<id>`（`id` 為原始服務識別碼，例如 `系統：youtube_listener`）。此頁僅限管理員使用。頁首會顯示前端建置版本（`<package 版本>-<UTC+8 的 YYYYMMDD>+<build UNIX 時間戳>`，由 Vite 寫入 `<head>` 的 `app-version` meta）；頁尾「保留一切權利」旁的 ⓘ 也會開啟「關於」視窗顯示同一個版本。

</details>

### 其他頁面

- **聯絡我們**：Discord 與其他聯絡方式。
- **服務條款 / 隱私權政策**：`/tos`、`/privacy`。
- **404**：所有未匹配路徑顯示 `NotFound.vue`。

<details>
<summary>前端路由一覽（15 個頁面路由）</summary>

| 路由              | 頁面        | 說明                                                                 |
| ----------------- | ----------- | -------------------------------------------------------------------- |
| `/`               | Welcome     | 五張投影片的歡迎頁                                                   |
| `/server`         | Server      | 加入伺服／法規與資料／地圖檔                                         |
| `/vod`            | VOD         | 直播隨選、TAG 篩選與時數計算                                         |
| `/penalty`        | Penalty     | 列表／統計／圖例                                                     |
| `/contact`        | Contact     | 聯絡我們                                                             |
| `/wheel`          | Wheel       | 加權幸運轉盤                                                         |
| `/tos`            | ToS         | 服務條款                                                             |
| `/privacy`        | Privacy     | 隱私權政策                                                           |
| `/leaderboard`    | Leaderboard | 水星幣排行與前三名頒獎台                                             |
| `/profile`        | Profile     | 個人頁：身分、水星幣餘額與交易記錄、YouTube 頻道綁定與解綁（需登入） |
| `/link`           | （重定向）  | 舊書籤導向 `/profile`（綁定已改為個人頁內的 Modal）                  |
| `/link/result`    | LinkResult  | OAuth 連結結果頁（成功顯示頻道 ID，失敗顯示對應訊息）                |
| `/settings`       | Setting     | 管理員設定（導覽列僅對管理員顯示）                                   |
| `/settings/audit` | Audit       | 稽核紀錄頁，管理員，從設定頁的按鈕進入，不在主導覽列                 |
| 其他路徑          | NotFound    | `/:pathMatch(.*)*` 的 404 頁面                                       |

> 路由定義在 `web/router.ts`，共 15 個頁面路由，另有 `/setting` → `/settings` 的重新導向與 1 個 catch-all。

</details>

---

## API 文件

所有路由以 `/v1` 開頭，由 actix-web 提供，只接受 GET 與 POST。CORS 允許以下來源：

- `http://localhost:5173`
- `https://mercuryland.pp.ua`
- `https://www.mercuryland.pp.ua`

管理員路由需要驗證 JWT，且 token 必須帶有 `admin: true` claim（例如 `admin: false` 的普通使用者 token 會被拒絕）。驗證方式依 handler 而異：`/v1/setting/*`、`/v1/audit/*` 使用 `Authorization: Bearer <token>`；VOD、懲罰、轉盤與圖片上傳則讀取請求 body／multipart 中的 `token` 欄位。前端 axios 攔截器會在非白名單請求自動加上 Bearer；白名單包含 penalty list、penalty detail、video list、leaderboard、auth login、auth logout 與 ping。

<details>
<summary>API 端點總表（35 條 /v1 路由）</summary>

### 認證

| 方法 | 路徑                        | 說明                                                                                                    | 權限 |
| ---- | --------------------------- | ------------------------------------------------------------------------------------------------------- | ---- |
| GET  | `/v1/ping`                  | 健康檢查                                                                                                | 公開 |
| GET  | `/v1/auth/discord/start`    | 產生一次性 state 並導向 Discord OAuth2 授權頁                                                           | 公開 |
| GET  | `/v1/auth/discord/callback` | 以授權碼換取 Discord 身分：state 對應登入流程時簽發 JWT 並導回前端；對應連結流程時改為綁定 YouTube 頻道 | 公開 |
| POST | `/v1/auth/login`            | 以 Discord `/auth` 驗證碼換取 JWT（舊版備用流程）                                                       | 公開 |
| POST | `/v1/auth/tick`             | JWT 續期（新的 24 小時有效期，重新計算 `admin` claim）                                                  | 公開 |
| POST | `/v1/auth/logout`           | 撤銷 JWT（記憶體內登出）                                                                                | 公開 |

### 頻道連結

| 方法 | 路徑                              | 說明                                                                                                                                                                           | 權限       |
| ---- | --------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ---------- |
| POST | `/v1/link/start`                  | 依 body 的 `provider`（`discord` 或 `google`）建立一次性 link intent，回傳 `{"url": ...}` 授權網址                                                                             | 登入使用者 |
| POST | `/v1/link/unlink`                 | 解除呼叫者 Discord 帳號與 YouTube 頻道的綁定（`discord` 設為 NULL、寫入 `user.unlink` 稽核，不重置冷卻）；未綁定回 409                                                         | 登入使用者 |
| POST | `/v1/auth/google/listener/start`  | 建立一次性 listener state，回傳 `{"url": ...}` Google 授權網址（`access_type=offline`），供監聽器取得離線 refresh token                                                        | 管理員     |
| GET  | `/v1/auth/google/listener/status` | 回傳 `{"authorized_at": ...}`：上次寫入 `data/youtube.secret` 的檔案時間（RFC 3339），尚未授權時為 `null`                                                                      | 管理員     |
| GET  | `/v1/auth/google/callback`        | Google OAuth2 回呼：state 對應 link intent 時綁定該 Google 帳號旗下的 YouTube 頻道；對應 listener state 時將 refresh token 寫入 `data/youtube.secret`；302 導回 `/link/result` | 公開       |

> 兩條連結路徑（Discord `connections` scope 與 Google `youtube.readonly` scope）最後都走同一個綁定服務，成功或失敗都會導向前端 `/link/result` 頁面。綁定成功時會寫入 `link_cooldown`，同一個 Discord 帳號 2 小時內不能再綁定（解綁也一樣）；冷卻中會導向 `?status=error&reason=cooldown`。監聽器授權也共用同一個 Google callback，成功時導向 `?status=ok&listener=1`。

### 個人頁

| 方法 | 路徑                       | 說明                                                                                                                                                                                                                             | 權限       |
| ---- | -------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------- |
| GET  | `/v1/profile/me`           | 登入者的水星幣餘額、綁定的 YouTube 頻道（含 `thumbnail_url`）與綁定冷卻剩餘秒數、是否為頻道會員 `sponsor`（30 天內見過會員留言；`discord_id` 以字串回傳；查無 user 列時 `coin` 為 0、`youtube` 為 `null`、`sponsor` 為 `false`） | 登入使用者 |
| GET  | `/v1/profile/transactions` | 登入者的水星幣交易記錄（`?limit=&offset=`，`limit` 預設 20、上限 100；回傳 `X-Total-Count`，依 `id` 由新到舊）                                                                                                                   | 登入使用者 |

> 兩個端點只讀取呼叫者自己的資料（以 JWT 的 `discord_id` 查詢），不寫稽核。`/v1/auth/tick` 續期時會用 `discord_id` 重查 `user` 表重算 `youtube` claim，所以解綁後最慢在下次續期（10 分鐘內）生效。

### 轉盤

| 方法 | 路徑               | 說明                                      | 權限   |
| ---- | ------------------ | ----------------------------------------- | ------ |
| POST | `/v1/wheel/submit` | 建立懲罰並廣播至 Discord（token 在 body） | 管理員 |

### VOD

| 方法 | 路徑                    | 說明                            | 權限   |
| ---- | ----------------------- | ------------------------------- | ------ |
| GET  | `/v1/video/list`        | 列出全部 VOD                    | 公開   |
| POST | `/v1/video/upload-json` | 以 multipart 上傳 JSON 批次匯入 | 管理員 |
| POST | `/v1/video/insert`      | 新增單筆 VOD                    | 管理員 |
| POST | `/v1/video/delete`      | 刪除 VOD                        | 管理員 |
| POST | `/v1/video/update`      | 更新 VOD                        | 管理員 |
| POST | `/v1/video/metadata`    | 依 YouTube 影片 ID 抓取後設資料 | 公開   |

### 懲罰

| 方法 | 路徑                         | 說明                                                | 權限   |
| ---- | ---------------------------- | --------------------------------------------------- | ------ |
| GET  | `/v1/penalty/list`           | 懲罰列表（`?limit=&offset=`，回傳 `X-Total-Count`） | 公開   |
| GET  | `/v1/penalty/detail/{id}`    | 單筆懲罰詳情                                        | 公開   |
| POST | `/v1/penalty/insert`         | 新增懲罰                                            | 管理員 |
| POST | `/v1/penalty/delete`         | 刪除懲罰                                            | 管理員 |
| POST | `/v1/penalty/update`         | 更新懲罰                                            | 管理員 |
| POST | `/v1/penalty/detail/update`  | 更新懲罰 HTML 詳情                                  | 管理員 |
| POST | `/v1/penalty/history/update` | 更新懲罰歷史紀錄                                    | 管理員 |

### 排行榜與設定

| 方法 | 路徑                 | 說明                      | 權限   |
| ---- | -------------------- | ------------------------- | ------ |
| GET  | `/v1/leaderboard`    | 水星幣排行榜              | 公開   |
| GET  | `/v1/setting/backup` | 下載 SQLite 備份          | 管理員 |
| GET  | `/v1/setting/config` | 讀取設定（需 `?id=0..4`） | 管理員 |
| POST | `/v1/setting/config` | 更新設定                  | 管理員 |

### 圖片

| 方法 | 路徑                   | 說明                   | 權限   |
| ---- | ---------------------- | ---------------------- | ------ |
| POST | `/v1/image/upload`     | 以 multipart 上傳圖片  | 管理員 |
| GET  | `/v1/image/get/{name}` | 依 UUIDv5 名稱取得圖片 | 公開   |

### 稽核

| 方法 | 路徑               | 說明                                                                                                                                                             | 權限   |
| ---- | ------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------ |
| GET  | `/v1/audit/list`   | 稽核日誌列表（`?from=&to=&category=&actor=&action=&limit=&offset=`；`from`／`to` 為含端點的 `YYYY-MM-DD`，最長 366 天；相容舊版 `?date=`；回傳 `X-Total-Count`） | 管理員 |
| GET  | `/v1/audit/actors` | 依 Discord／YouTube ID 查詢頭像與名稱（`?ids=`／`?youtube=` 逗號分隔，各上限 100 個）                                                                            | 管理員 |

> 已註冊路由共 **35 條**。管理員判定方式：管理員 API 只接受 JWT 中 `admin: true` 的 claim；此 claim 於登入時依 `data/config.json` 的 `discord.admin` 清單計算，並在每次 `/v1/auth/tick` 續期時重新計算。

</details>

---

## Discord 指令

機器人以 poise / serenity 實作，使用全域斜線指令，指令描述與回應皆為繁體中文。共有 9 個頂層指令、18 個含子指令。

<details>
<summary>指令一覽（9 個頂層指令、18 個含子指令）</summary>

| 指令                 | 說明                                                                                                                                                                                  |
| -------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `/auth`              | （管理）產生 8 碼英數驗證碼（舊版登入備用，30 分鐘內有效、單次使用）                                                                                                                  |
| `/coin`              | 查詢自己或指定 YouTube 頻道的水星幣餘額                                                                                                                                               |
| `/give`              | （管理）給予或扣除指定使用者的水星幣                                                                                                                                                  |
| `/link`              | 連結 Discord 與 YouTube 頻道；未連結時以 ephemeral（僅自己可見）訊息回覆兩條 OAuth 授權連結（Discord `connections` 或 Google），冷卻中則提示剩餘時間，不再使用 Device Flow 私訊驗證碼 |
| `/unlink`            | 解除 Discord 與 YouTube 頻道連結                                                                                                                                                      |
| `/help`              | 顯示指令教學                                                                                                                                                                          |
| `/refund close`      | （管理）關閉退款討論串                                                                                                                                                                |
| `/refund reopen`     | （管理）重新開啟退款討論串                                                                                                                                                            |
| `/purchase booster`  | 購買懲罰加倍卡（等級 2–9 + 懲罰內容），公告於水星幣頻道                                                                                                                               |
| `/purchase overtime` | 購買加班台時數（小時 + 留言），每小時 1000 水星幣                                                                                                                                     |
| `/vote nominate`     | 提名投票選項                                                                                                                                                                          |
| `/vote revoke`       | 撤回提名                                                                                                                                                                              |
| `/vote deadline`     | 設定投票截止時間                                                                                                                                                                      |
| `/vote conclude`     | 結算投票結果                                                                                                                                                                          |
| `/vote clear`        | 清除投票資料                                                                                                                                                                          |
| `/anonymous create`  | **已停用**（匿名頻道功能不再載入 Discord bot）                                                                                                                                        |

> `/link` 指令本身不再有 poise 冷卻，改由伺服器端擋：綁定成功時寫入 `link_cooldown`，同一個 Discord 帳號 2 小時內不能再綁定（解綁也一樣），冷卻中會以 ephemeral 訊息提示剩餘時間。YouTube 聊天室也支援文字指令 `/purchase booster <等級> <內容>`，由監聽器直接處理。

</details>

---

## 資料庫結構

<details>
<summary>資料表結構（Schema v16）</summary>

Schema 由 `src/database/migration/` 中的 **16 個已套用遷移**（v1 → v16）管理；啟動時比對 `PRAGMA user_version`，自動執行尚未套用的版本。連線已開啟 `PRAGMA foreign_keys=ON`，但目前沒有實際的 FOREIGN KEY 宣告。

### user（使用者與水星幣）

| 欄位                | 型別     | 限制                      | 說明                                           |
| ------------------- | -------- | ------------------------- | ---------------------------------------------- |
| `id`                | INTEGER  | PRIMARY KEY AUTOINCREMENT | 主鍵                                           |
| `youtube`           | TEXT     | UNIQUE, NOT NULL          | YouTube 頻道 ID（主要查詢鍵）                  |
| `discord`           | BIGINT   | UNIQUE, nullable          | Discord 使用者 ID                              |
| `display`           | TEXT     | NOT NULL                  | 顯示名稱                                       |
| `coin`              | INTEGER  | NOT NULL                  | 水星幣餘額                                     |
| `updated_at`        | DATETIME | NOT NULL                  | 最後更新時間                                   |
| `youtube_thumbnail` | TEXT     | nullable                  | YouTube 頻道頭像網址（綁定或聊天室監聽器寫入） |
| `sponsor_seen_at`   | DATETIME | nullable                  | 監聽器最後一次看到該使用者以會員身分留言的時間 |

### link_cooldown（連結冷卻）

| 欄位             | 型別     | 限制        | 說明                            |
| ---------------- | -------- | ----------- | ------------------------------- |
| `discord_id`     | BIGINT   | PRIMARY KEY | Discord 使用者 ID               |
| `last_linked_at` | DATETIME | NOT NULL    | 上次成功綁定 YouTube 頻道的時間 |

### coin_transaction（水星幣交易記錄）

| 欄位         | 型別     | 限制                      | 說明                                                      |
| ------------ | -------- | ------------------------- | --------------------------------------------------------- |
| `id`         | INTEGER  | PRIMARY KEY AUTOINCREMENT | 主鍵（遞增，作為排序鍵）                                  |
| `user_id`    | INTEGER  | NOT NULL                  | 對應 `user.id`（邏輯關聯，不宣告 FOREIGN KEY）            |
| `action`     | TEXT     | NOT NULL                  | `earn`／`purchase_booster`／`purchase_overtime`／`adjust` |
| `amount`     | INTEGER  | NOT NULL                  | 帶正負號的變動量                                          |
| `balance`    | INTEGER  | NOT NULL                  | 交易後餘額                                                |
| `source`     | TEXT     | NOT NULL                  | 與對應 `coin.*` 稽核相同的來源字串                        |
| `extra`      | TEXT     | nullable                  | 與稽核 `extra` 相同的 JSON 字串                           |
| `created_at` | DATETIME | NOT NULL                  | 交易時間                                                  |

索引 `coin_transaction_i0` 建在 `(user_id, id DESC)`，供個人頁分頁查詢。每次 `user.coin` 變動（聊天賺幣、加倍卡、加班台、管理員調整）都會在**同一個資料庫交易內**寫入一列，與 `coin.*` 稽核並存；記錄自 v2.28.0 起算，不回溯舊資料，永久保留。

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

| 鍵值 | 名稱               | 用途                       |
| ---- | ------------------ | -------------------------- |
| 0    | `ChannelPenalty`   | 懲罰公告 Discord 頻道 ID   |
| 1    | `ChannelCoin`      | 水星幣公告 Discord 頻道 ID |
| 2    | `ChannelVote`      | 投票 Discord 頻道 ID       |
| 3    | `MessageVote`      | 投票訊息 ID                |
| 4    | `YoutubeChannelId` | 監聽的 YouTube 頻道 ID     |

### anonymous（匿名頻道，已停用）

> **2026-11 起停用**：後端模組、Discord 指令與事件處理不再編譯，`GET /v1/anonymous/list` 也不再註冊；設定頁保留灰色「已停用」卡片。資料表與以下欄位保留供歷史查詢。

| 欄位         | 型別     | 限制        | 說明                     |
| ------------ | -------- | ----------- | ------------------------ |
| `id`         | INTEGER  | PRIMARY KEY | 主鍵                     |
| `author`     | BIGINT   | NOT NULL    | 投稿者 Discord 使用者 ID |
| `updated_at` | DATETIME | NOT NULL    | 投稿時間                 |

> 原始匿名內容在 v12 已從資料庫移除；實際內容保存在 Discord 的匿名 Embed，資料庫只保留作者與時間中繼資料。

</details>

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

<details>
<summary>加倍卡與加班台時數</summary>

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

</details>

---

## 身分驗證

身分驗證使用 Discord OAuth2 授權碼流程，管理員名單來自 `data/config.json` 的 `discord.admin`；完整登入、頻道連結與監聽器授權流程見下方展開頁。

<details>
<summary>登入流程、頻道連結與監聽器授權細節</summary>

本專案使用 Discord OAuth2（Authorization Code Flow）登入：

1. 前端點擊「使用 Discord 登入」，導向 `GET /v1/auth/discord/start`。後端產生一次性 `state`（32 bytes 隨機 hex，10 分鐘有效、單次使用），並以 302 導向 Discord OAuth2 授權頁（`scope=identify connections`）。
2. Discord 導回 `GET /v1/auth/discord/callback?code=&state=`。後端驗證並消耗 state（無效或過期回 403），以授權碼向 Discord 換取 `access_token`，再取得 Discord 使用者資訊（ID、名稱、頭像）與 YouTube connection。
3. 後端依 `data/config.json` 的 `discord.admin` 清單計算 `admin` claim，以 **HMAC-SHA256** 簽發有效期 24 小時的 JWT（含 `iat`、`exp`、`discord_id`、`admin`，以及登入時取得的 `username`、`avatar`、`youtube` 個人化 claims），寫入 `auth.login` 稽核紀錄，並 302 導向 `{WEB_ORIGIN}/auth/callback#token=<jwt>`。
4. 前端 `DiscordCallback.vue` 從 URL fragment 讀取 token，存入 `localStorage`、呼叫 `POST /v1/auth/tick` 驗證、設定登入狀態後返回首頁。
5. `Login.vue` 每 10 分鐘呼叫 `POST /v1/auth/tick` 續期；續期時 `admin` 會依 `CONFIG.discord.admin` 重新計算，而不是沿用舊 token 的值。驗證碼登入與 `tick` 續期時，若 token 缺少 `username` 個人化 claim（舊版驗證碼登入或 2.27.2 之前簽發的 token），後端會用 bot token 向 Discord 查詢使用者名稱與頭像補進 claims，查不到就維持空；已有 `username` 的 token 續期時不會重複查詢。
6. axios 攔截器會替非白名單請求加上 `Authorization: Bearer <token>`。

> 舊版 8 碼驗證碼流程（Discord `/auth` + `POST /v1/auth/login`）暫時保留作為備用，簽發的 token 固定帶有 `admin: true`，預計下一版移除。登入彈窗的 Discord 按鈕下方也提供驗證碼備援登入。

> JWT 簽署金鑰在每次伺服器啟動時隨機產生。伺服器重啟後所有既有 session 立即失效，管理員必須重新登入。這是刻意的設計，避免永久管理員 session。

管理員身分由 `data/config.json` 的 `discord.admin` 陣列決定，登入時寫入 JWT 的 `admin` claim；所有管理員 API 只認 token 中的 `admin` claim，不再於每次請求查詢名單，因此修改 `data/config.json` 並重啟後，最慢會在下次續期（10 分鐘內）生效。

### 連結 YouTube 頻道

Discord 帳號與 YouTube 頻道的綁定已從 Device Flow（驗證碼）改為兩條 OAuth 授權路徑，兩條共用同一組一次性 link intent（10 分鐘有效、單次使用）與同一個綁定服務，成功寫入 `user.link` 稽核紀錄：

1. **透過 Discord 連結**：前端呼叫 `POST /v1/link/start`（`provider: "discord"`，需有效 JWT），取得導向 Discord 授權頁的網址（`scope=identify connections`，與登入共用同一個 callback）。使用者需先在 Discord 使用者設定 → 連結 頁面綁定 YouTube。callback 時後端呼叫 Discord 的 `GET /users/@me/connections`，找出 `type == "youtube"` 的 connection（`id` 即 YouTube 頻道 ID、`name` 為頻道名稱）完成綁定，並 best-effort 以 `channels.list` 抓取頻道頭貼存入 `user.youtube_thumbnail`。
2. **透過 Google 授權**：前端呼叫 `POST /v1/link/start`（`provider: "google"`），取得導向 Google 帳號登入頁的網址（`scope=https://www.googleapis.com/auth/youtube.readonly`；client 設定沿用 `YOUTUBE_TOKEN`，回呼網址來自 `GOOGLE_OAUTH_REDIRECT_URI`）。callback 時後端呼叫 `GET /youtube/v3/channels?part=snippet&mine=true` 取得該帳號旗下的頻道（含 `snippet.thumbnails` 頭貼）完成綁定。

Discord 的 `/link` 指令不再私訊 Device Flow 驗證碼，改為直接回覆上述兩條授權連結（ephemeral 訊息，各綁定一組 link intent）。無論從網頁或 Discord 進入，結果都會導向前端 `/link/result` 頁面（成功顯示頻道 ID；失敗依 `reason` 顯示對應訊息）。

**綁定冷卻**：綁定成功時，共用的綁定服務會在同一個交易內把綁定時間寫入 `link_cooldown`；同一個 Discord 帳號 2 小時內不能再綁定，解除連結後重新綁定也一樣。冷卻中呼叫綁定服務會回傳 `ServerError::Conflict("link_cooldown")`，不寫任何資料、不寫稽核紀錄；OAuth callback 將其導向 `/link/result?status=error&reason=cooldown`。`/link` 指令在開頭查詢冷卻，冷卻中直接以 ephemeral 訊息提示剩餘時間（不再使用 poise cooldown）。

### 授權 YouTube 監聽器

YouTube 監聽器不再使用 OAuth2 Device Flow（私訊驗證碼），改用 **Google OAuth2 授權碼流程 + 離線 refresh token**，與頻道連結的 Google 路徑共用同一支 OAuth client（`YOUTUBE_TOKEN`）與同一個 callback（`/v1/auth/google/callback`）：

1. 管理員在網站設定頁按「授權 YouTube 監聽器」，前端呼叫 `POST /v1/auth/google/listener/start`（admin only），後端建立一次性 listener state（10 分鐘有效、單次使用）並回傳 Google 授權網址（`scope=youtube.readonly`、`access_type=offline`、`prompt=consent`，確保一定發放 refresh token）。
2. 完成授權後，callback 交換授權碼並把 refresh token 以 `AuthorizedUserSecret` JSON 格式（`client_id`、`client_secret`、`refresh_token`、`type: authorized_user`，權限 0600、先寫暫存檔再 rename）寫入 `data/youtube.secret`，成功時寫入 `auth.youtube_listener_authorized` 稽核紀錄，並導向 `/link/result?status=ok&listener=1`。
3. 監聽器啟動時讀取 `data/youtube.secret`（yup_oauth2 的 `AuthorizedUserAuthenticator` 只用 refresh token 換 access token，不會觸發任何互動流程）；檔案不存在或格式無效時會私訊第一位管理員提示重新授權，並由重啟迴圈每 60 秒重試，授權完成後會自動接上新的 token。

</details>

---

## 本地開發

### 前置需求

- **Rust**：edition 2024，stable toolchain
- **cargo-dotenv**：`cargo install cargo-dotenv`（`cargo dev` 用它載入 `.env`）
- **Node.js** 20+ 與 npm
- SQLite 由 `rusqlite` 的 bundled feature 提供，無需另外安裝

### 環境變數

在專案根目錄建立 `.env`（已列入 `.gitignore`）：

| 變數                          | 說明                                                                                                   |
| ----------------------------- | ------------------------------------------------------------------------------------------------------ |
| `DISCORD_TOKEN`               | Discord Bot Token                                                                                      |
| `YOUTUBE_TOKEN`               | YouTube OAuth 用戶端密鑰 JSON（監聽器授權與 Google 連結流程共用同一支 client）                         |
| `DISCORD_OAUTH_CLIENT_ID`     | Discord OAuth2 用戶端 ID（必填，缺少時登入／連結端點回 503）                                           |
| `DISCORD_OAUTH_CLIENT_SECRET` | Discord OAuth2 用戶端密鑰（必填）                                                                      |
| `DISCORD_OAUTH_REDIRECT_URI`  | Discord OAuth2 回呼網址（必填，需與 Discord Developer Portal 設定一致；登入與連結共用同一個 callback） |
| `GOOGLE_OAUTH_REDIRECT_URI`   | Google OAuth2 回呼網址（連結流程必填，需與 Google Cloud Console 設定一致；缺少時連結端點回 503）       |
| `WEB_ORIGIN`                  | 登入／連結完成後導回的前端來源；可選，預設 `https://www.mercuryland.pp.ua`                             |
| `AUDIT_LOG_DIR`               | 稽核日誌目錄；預設為相對於工作目錄的 `logs`                                                            |

`cargo dev` 會透過 `cargo-dotenv` 自動載入根目錄的 `.env`；直接跑 `cargo run` 不會讀取 `.env`，需要先把變數匯出到環境。

### 設定檔

`data/config.json`：管理員 Discord 使用者 ID 清單。

```json
{
    "discord": {
        "admin": ["你的Discord使用者ID"]
    }
}
```

其他執行期檔案：

- `data/sqlite.db`：SQLite 資料庫（WAL 模式）
- `data/youtube.secret`：YouTube 監聽器的 `AuthorizedUserSecret` JSON（由管理員在設定頁完成「授權 YouTube 監聽器」後寫入；舊版 Device Flow 的 token 檔格式已不相容，需重新授權一次）
- `logs/`：稽核日誌（每日依分類分檔，可用 `AUDIT_LOG_DIR` 覆寫；已結束的日期會自動壓縮為 `.log.gz`）

> 若 `data/youtube.secret` 不存在或格式無效，YouTube 監聽器會私訊第一位管理員，提示到網站設定頁按「授權 YouTube 監聽器」重新授權；授權完成後監聽器會在下次重試時自動使用新的 token。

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

<details>
<summary>建置與格式化指令</summary>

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

</details>

---

## 測試

### 後端

- 使用各模組內的 `#[cfg(test)]` 單元測試。
- 執行 `cargo test`。
- 測試涵蓋資料庫遷移（從空白資料庫遷移到 v16、跳過已是最新版本、拒絕未來版本）、水星幣規則、JWT 驗證、設定存取、YouTube 直播 ID 解析等。

### 前端

- 使用 **Vitest 4 + jsdom**；測試檔位於 `web/composables/tests/`，與 composable 放在同一專案內。
- `web/test/setup.ts` 會 mock `vuestic-ui` 的 `useToast`，避免 composable 測試需要完整的 Vue 插件環境。

```sh
npm test           # 單次執行
npm run test:watch # 監看模式
npx vue-tsc --noEmit
npm run format:check
```

> CI 的 `check.yml` 會執行 `npm test`（以及 Rust 測試、格式檢查與前端型別檢查）。

---

## CI/CD

`.github/workflows/` 包含三個 workflow。

<details>
<summary>CI/CD 流程細節</summary>

### check.yml（Pull Request）

依變更路徑啟動對應工作：

| 工作    | 內容                                                                                                                     |
| ------- | ------------------------------------------------------------------------------------------------------------------------ |
| Rust    | `cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D clippy::correctness -D clippy::suspicious`、`cargo test` |
| Docker  | 以 PR 的 secrets 作為 build args 建置 Docker 映像                                                                        |
| Vue.js  | `npm ci`、`npm run format:check`、`npx vue-tsc --noEmit`、`npm test`、`npm run build`                                    |
| Version | 比對 `Cargo.toml` 與 `package.json` 的版本是否一致                                                                       |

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

</details>

---

## 部署

<details>
<summary>前端與後端部署細節</summary>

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

</details>

---

## 稽核紀錄（Audit Log）

管理員與機器人的重要寫入操作都會寫入稽核日誌，方便事後追查誰在何時改了什麼。稽核是旁路行為：寫入失敗只會記錄錯誤，**不會讓業務操作失敗**。日誌為每日分檔的 JSONL（`logs/{category}-YYYY-MM-DD.log`，已結束的日期自動壓縮為 `.log.gz`）；保留期限：`auth` 3 個月、`coin` 與 `wheel` 6 個月，其餘分類永久保存。

<details>
<summary>稽核紀錄格式、分類與維運細節</summary>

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
- 已結束的日期（嚴格早於今天）會由應用程式自動壓縮為 `logs/{category}-YYYY-MM-DD.log.gz`：先寫入同目錄的 `.gz.tmp`，改名成功後才刪除原檔；當天的檔案仍在寫入，絕不會被壓縮。若 `.log.gz` 已存在則跳過該檔。
- 稽核檢視器會自動解壓 `.log.gz` 讀取。
- 每行一個 UTF-8 JSON 物件（JSON Lines），時間為含毫秒的 RFC3339，時區固定 `+08:00`。
- 範例（未使用的欄位會是 `null`）：

<!-- prettier-ignore -->
```json
{"schema":1,"time":"2026-11-30T21:03:21.123+08:00","category":"penalty","actor":{"kind":"admin","id":"000000000000000000"},"action":"penalty.insert","target":{"table":"penalty","id":"42"},"before":null,"after":{"id":42,"date":"2026-12-01","name":"喝水","detail":"<p>喝水 3000ml</p>","state":0,"history":[]},"amount":null,"balance":null,"source":"web:/v1/penalty/insert","extra":null}
```

| 欄位                     | 說明                                                     |
| ------------------------ | -------------------------------------------------------- |
| `schema`                 | 格式版本，目前為 `1`                                     |
| `time`                   | UTC+8 的 RFC3339 時間（含毫秒）                          |
| `category`               | 分類，同時決定檔名                                       |
| `actor.kind`／`actor.id` | 操作者類型與識別碼                                       |
| `action`                 | 動作名稱（見下表）                                       |
| `target`                 | 受影響的資料表與 id                                      |
| `before`／`after`        | 變更前後的資料（已消毒）                                 |
| `amount`／`balance`      | 水星幣異動量與異動後餘額                                 |
| `source`                 | 來源，例如 `web:/v1/penalty/insert`、`youtube:live_chat` |
| `extra`                  | 其他補充資訊                                             |

### 分類與動作

| 分類      | 動作                                                                                                    | 保留期限 |
| --------- | ------------------------------------------------------------------------------------------------------- | -------- |
| `auth`    | `auth.code_issued`、`auth.login`、`auth.login_failed`、`auth.logout`                                    | 3 個月   |
| `penalty` | `penalty.insert`、`penalty.update`、`penalty.update_detail`、`penalty.update_history`、`penalty.delete` | 永久     |
| `video`   | `video.insert`、`video.update`、`video.delete`、`video.upload_summary`                                  | 永久     |
| `image`   | `image.upload`                                                                                          | 永久     |
| `setting` | `setting.config_set`                                                                                    | 永久     |
| `wheel`   | `wheel.submit`                                                                                          | 6 個月   |
| `coin`    | `coin.earn`、`coin.adjust`、`coin.purchase_booster`、`coin.purchase_overtime`                           | 6 個月   |
| `user`    | `user.link`、`user.unlink`                                                                              | 永久     |
| `vote`    | `vote.message_id_set`                                                                                   | 永久     |

### 操作者類型

| `actor.kind` | 說明                                             |
| ------------ | ------------------------------------------------ |
| `admin`      | Web JWT 管理員，`id` 為 Discord 使用者 ID        |
| `discord`    | Discord 斜線指令                                 |
| `youtube`    | YouTube 直播聊天室                               |
| `system`     | 系統自動行為                                     |
| `anonymous`  | 未帶有效 token 的 web 請求（僅記錄可取得的部分） |

### 隱私與消毒

- 不記錄圖片 BLOB、JWT 或明文的驗證碼。
- 超過 32 KiB 的字串會替換為 `{"truncated":true,"len":…,"sha256":…,"preview":…}`。
- `data`、`token`、`secret`、`authorization` 等金鑰（不分大小寫、遞迴）會整個移除。
- 登入 IP 屬於個人資料，請依隱私權政策妥善保存與存取。

### 失敗與保存

- 稽核寫入失敗只會在一般日誌記錄錯誤，業務操作照常完成。
- 若日誌目錄無法建立／寫入，啟動時會記錄錯誤並停用稽核，服務仍可運作。
- 應用程式在啟動時與每隔 24 小時執行一次日誌維護，順序如下：先釋放所有非當天的開啟檔案控制代碼（避免已刪除或重新命名的檔案仍被開啟的 handle 佔用，導致空間無法釋放），再把已結束日期壓縮為 `.log.gz`，最後刪除超過保存期限的 `{category}-YYYY-MM-DD.log`／`.log.gz`。`auth` 保留 3 個月，`coin` 與 `wheel` 保留 6 個月，其餘分類永久保存（見上方分類表）。
- 主機端備份腳本若仍會刪除稽核日誌，請移除該段刪除邏輯；gzip 壓縮可以保留，應用程式會直接讀取 `.log.gz`。否則永久保存的分類仍會被主機腳本刪掉。該腳本含有 R2 憑證，刻意不納入此儲存庫，也不會被同步到 R2。

### 登入與登出

- Web JWT 帶有 Discord 使用者 ID（`discord_id`）、`admin` boolean claim，以及登入時取得的 `username`、`avatar`、`youtube` 個人化 claims；所有管理員 API 只接受 `admin: true` 的 token，`/v1/auth/tick` 續期時會依 `discord.admin` 重新計算 `admin`，並以 `discord_id` 重查 `user` 表重算 `youtube` claim（解綁後最慢 10 分鐘內反映）。
- Discord OAuth2 登入會寫入 `auth.login`（`extra.via = "discord_oauth"`、`extra.admin`、`extra.peer_ip`）；舊版驗證碼登入亦寫入 `auth.login`。
- `POST /v1/auth/logout` 會在記憶體中撤銷 token 並寫入 `auth.logout`；撤銷表在伺服器重啟後清空。
- 直接關閉分頁或 token 自然到期**不會**產生登出稽核紀錄。

### 與 R2 備份的關係

- 既有的 `r2_backup.sh` 只快照 `data/sqlite.db`；稽核日誌預設留在主機本機，不會進入資料庫備份。
- 主機端備份腳本（含 R2 憑證）不在此儲存庫中；只有資料庫快照會同步到 R2。稽核日誌的保留策略改由應用程式負責，請勿再讓該腳本刪除日誌。
- 若要長期歸檔，請在清理前把日誌同步到**另一個 R2 前綴**，並在該前綴設定生命週期規則。
- 不要把日誌加入 `/v1/setting/backup` 的下載內容。

</details>

---

## 專案結構

<details>
<summary>專案目錄結構</summary>

```
mercuryland/
├── web/                              # Vue 3 前端
│   ├── main.ts                       # 應用程式進入點（Vuestic、router、全域樣式）
│   ├── router.ts                     # 15 個頁面路由、/setting → /settings 重新導向、1 個 404 catch-all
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
│   │   ├── link/                     # 連結 YouTube 頻道頁與 OAuth 結果頁
│   │   ├── contact/                  # 聯絡我們
│   │   └── law/                      # 服務條款、隱私權政策
│   ├── composables/                  # axios、authState、penalty、vod、storage、viewMode 等
│   │   └── tests/                    # composable 的 Vitest 測試
│   ├── assets/data/                  # 靜態 JSON（法規、地圖、排程、伺服器資訊等）
│   └── test/setup.ts                 # Vitest setup（mock useToast）
├── src/                              # Rust 後端
│   ├── main.rs                       # 三個 tokio 任務的入口
│   ├── lib.rs                        # 模組宣告
│   ├── config.rs                     # .env、data/config.json、驗證碼狀態
│   ├── error.rs                      # ServerError
│   ├── audit.rs                      # JSONL 稽核日誌寫入器（每日依分類分檔）
│   ├── webpage/                      # actix-web API
│   │   ├── mod.rs                    # 35 條路由註冊、CORS
│   │   ├── auth/                     # Discord OAuth（登入＋連結）、Google OAuth 回呼（連結＋監聽器授權）、link/listener state、login、tick、JWT 驗證
│   │   ├── wheel/                    # 幸運轉盤 submit
│   │   ├── video/                    # VOD CRUD、metadata、批次上傳
│   │   ├── penalty/                  # 懲罰 CRUD、詳情、歷史
│   │   ├── profile/                  # 個人頁：餘額與綁定狀態、水星幣交易記錄
│   │   ├── leaderboard/              # 排行榜
│   │   ├── setting/                  # 設定讀寫、資料庫備份
│   │   ├── image/                    # 圖片上傳與讀取
│   │   ├── anonymous/                # （已停用，保留未編譯）匿名頻道 handler
│   │   └── ping.rs                   # 健康檢查
│   ├── discord/                      # poise/serenity 指令與事件處理
│   │   └── anonymous.rs              # （已停用，保留未編譯）匿名按鈕／Modal
│   ├── youtube/                      # 直播偵測與聊天室監聽
│   ├── coin/                         # 水星幣規則與聊天室指令
│   └── database/                     # SQLite 存取層
│       └── migration/                # v1 → v16 的 16 個已套用遷移
├── styles/                           # style.css、va-modal-glass.css、welcome-animations.css
├── public/                           # 圖示、歡迎頁圖片、音效、Google 驗證與 .well-known
├── data/                             # 執行期資料（sqlite.db、config.json、youtube.secret）
├── logs/                             # 稽核日誌（執行期產生，預設 logs/，不進版控）
├── .github/workflows/                # check.yml、publish.yml、build.yml
├── Dockerfile
├── Cargo.toml / Cargo.lock
├── package.json / package-lock.json
├── vite.config.ts / vitest.config.ts
├── tailwind.config.js / postcss.config.js
└── tsconfig.json / tsconfig.node.json
```

</details>

---

## 第三方整合

<details>
<summary>第三方服務一覽</summary>

| 服務                    | 用途                                                                                                                                                         |
| ----------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| **Discord**             | 機器人、斜線指令、OAuth2 登入、公告、匿名頻道與退款流程                                                                                                      |
| **YouTube Data API v3** | 直播偵測、聊天室訊息讀取（60 秒輪詢）、OAuth 2.0 授權碼流程（監聽器離線 refresh token；頻道連結走 Discord `connections` 與 Google OAuth `youtube.readonly`） |
| **YouTube 直播頁面**    | 由 `/channel/{id}/live` 的 HTML 解析直播 video ID                                                                                                            |
| **Cloudflare Pages**    | 前端靜態託管與自動部署                                                                                                                                       |
| **Cloudflare Tunnel**   | 後端 SSH 部署隧道與 `api.mercuryland.pp.ua` 反向代理                                                                                                         |
| **Google Fonts**        | Source Sans Pro、Playfair Display、Material Icons                                                                                                            |

</details>

---

## 開發者備註

以下是目前程式碼中已知、但尚未影響主要流程的落差：

- 匿名頻道功能自 2026-11 起停用：`src/webpage/anonymous/`、`src/discord/anonymous.rs`、`src/database/anonymous.rs` 不再納入編譯（檔案保留），設定頁的「匿名頻道」卡片改為灰色停用狀態。
- v1 曾建立 `wheel` 資料表；目前的轉盤流程只使用 `/v1/wheel/submit`，該表在後續遷移中已不再使用。

---

## 常見問題

### 水星幣怎麼取得？

在 YouTube 直播聊天室發送文字訊息即可自動獲得。一般觀眾每則 1 幣、每日首則 10 幣、每日上限 50 幣；頻道會員加倍。詳見[水星幣經濟](#水星幣經濟)。

### 為什麼伺服器重啟後需要重新登入？

JWT 簽署金鑰在每次啟動時隨機產生，重啟後所有既有 token 立即失效。這是刻意的安全設計，確保沒有永久管理員 session。

### 資料庫檔案在哪裡？

`data/sqlite.db`（WAL 模式，附帶 `-wal` 與 `-shm`）。可從管理設定下載備份，或直接以 `sqlite3` 查詢。

### 如何成為管理員？

將 Discord 使用者 ID 加入 `data/config.json` 的 `discord.admin` 陣列，重啟服務後生效；接著在網站點擊「使用 Discord 登入」授權即可。舊版仍可在 Discord 執行 `/auth` 取得驗證碼登入。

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

3. 版本號規則：**只有動到後端才需要 bump**。前端每次 push `main` 都會由 `publish.yml` 部署到 Cloudflare Pages，版號是建置時間戳流水號（`<package version>-<YYYYMMDD>+<unix>`），所以純前端改動不動 App 版號——連 patch 都不算。需要 bump 時四處同步：`Cargo.toml`、`package.json`、`Cargo.lock`、`package-lock.json`（CI 只檢查前兩者一致）。級距：
    - 同一模組內（不管改多少）→ patch
    - 跨模組，但 Rust 檔少於 5 個 → patch
    - 跨模組，且 Rust 檔 5 個以上 → minor
    - 跨模組大型重構／架構級重構 → major（少見）
    - 「模組」以功能為單位（VOD、稽核、金幣、轉盤、排行榜、Penalty、設定）：`web/components/<x>` + composables 加上 `src/webpage/<x>`、`src/database/<x>`；前後端一起改同一個功能仍算同一個模組。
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
