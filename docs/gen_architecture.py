#!/usr/bin/env python3
"""產生 docs/architecture.svg —— mercuryland 的系統架構圖（README「專案架構」那張）。

用法：
    python3 docs/gen_architecture.py

版面是手工排的（座標寫在本檔），不要直接改 architecture.svg；要調位置、改字、
加方塊都改這裡再重跑。版號、`.rs`／`.vue` 檔數、`/v1` 路由數、前端路由數、
Discord 指令數是從 repo 現況讀出來的，改完程式碼重跑就會跟上。

任何方塊的文字超出框、或行數塞不進高度時，會印出 OVERFLOW 並以 exit code 1 結束
（先修文字或加寬方塊，不要讓它默默裁掉）。

只有標準函式庫，Python 3.8+ 可跑。
"""

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = Path(__file__).resolve().parent / "architecture.svg"

W, H = 1440, 1200

FS = ("ui-monospace, SFMono-Regular, 'JetBrains Mono', Menlo, Consolas, "
      "'Liberation Mono', 'Noto Sans CJK TC', 'PingFang TC', 'Microsoft JhengHei', monospace")

C = {
    "frontend": ("rgba(8, 51, 68, 0.40)", "#22d3ee"),
    "backend": ("rgba(6, 78, 59, 0.40)", "#34d399"),
    "coin": ("rgba(251, 146, 60, 0.22)", "#fb923c"),
    "db": ("rgba(76, 29, 149, 0.40)", "#a78bfa"),
    "ext": ("rgba(30, 41, 59, 0.50)", "#94a3b8"),
    "oauth": ("rgba(136, 19, 55, 0.40)", "#fb7185"),
    "dep": ("rgba(30, 41, 59, 0.35)", "#64748b"),
}


# ---------------------------------------------------------------- repo 現況
def read(rel):
    return (ROOT / rel).read_text(encoding="utf-8")


VERSION = re.search(r'^version = "([^"]+)"', read("Cargo.toml"), re.M).group(1)
RS_COUNT = len(list((ROOT / "src").rglob("*.rs")))
VUE_COUNT = len(list((ROOT / "web").rglob("*.vue")))
API_ROUTES = read("src/webpage/mod.rs").count(".service(")
WEB_ROUTES = len(re.findall(r'path:\s*"', read("web/router.ts")))
# 頂層指令在 commands vec 縮排 12 格，子指令縮排 20 格
DISCORD_TOP = len(re.findall(r'^ {12}poise::Command \{', read("src/discord/mod.rs"), re.M))
DISCORD_SUB = len(re.findall(r'^ {20}poise::Command \{', read("src/discord/mod.rs"), re.M))
DISCORD_TOTAL = DISCORD_TOP + DISCORD_SUB

out = []
warnings = []


def esc(s):
    return s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


def add(s):
    out.append(s)


def text(x, y, s, size=9.5, fill="#94a3b8", anchor="start", weight="normal", spacing=None):
    extra = f' letter-spacing="{spacing}"' if spacing else ""
    add(
        f'<text x="{x}" y="{y}" font-size="{size}" fill="{fill}" text-anchor="{anchor}" '
        f'font-weight="{weight}"{extra}>{esc(s)}</text>'
    )


def tw(s, size):
    """粗估文字寬度：CJK 約 1em，ASCII 約 0.62em（等寬字）"""
    return sum((size if ord(ch) > 0x2E80 else size * 0.62) for ch in s)


def box(x, y, w, h, title, lines, kind, dashed=False, title_size=11.5, line_size=9.5, ls=None, rx=6):
    fill, stroke = C[kind]
    dash = ' stroke-dasharray="4,3"' if dashed else ""
    add(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{rx}" fill="#0b1220"/>')
    add(
        f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{rx}" fill="{fill}" '
        f'stroke="{stroke}" stroke-width="1.2"{dash}/>'
    )
    text(x + 12, y + 17, title, title_size, "#e2e8f0", weight="600")
    step = ls if ls else max(11.5, line_size * 1.3)
    for i, line in enumerate(lines):
        text(x + 12, y + 31 + i * step, line, line_size, "#94a3b8")
    avail = w - 24
    if tw(title, title_size) > avail:
        warnings.append(f"OVERFLOW title: {title!r} {tw(title, title_size):.0f} > {avail}")
    for line in lines:
        if tw(line, line_size) > avail:
            warnings.append(
                f"OVERFLOW line: {line!r} {tw(line, line_size):.0f} > {avail} (box {title!r})"
            )
    if 31 + (len(lines) - 1) * step + 4 > h:
        warnings.append(f"OVERFLOW height: {title!r} needs {31 + (len(lines) - 1) * step + 4} > {h}")


def container(x, y, w, h, label, kind, meta="", dashed=False):
    fill, stroke = C[kind]
    dash = ' stroke-dasharray="8,4"' if dashed else ""
    add(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="10" fill="{fill}" '
        f'stroke="{stroke}" stroke-width="1.2" stroke-opacity="0.75"{dash}/>')
    text(x + 16, y + 23, label, 11, stroke, weight="700", spacing="1.4")
    if meta:
        text(x + w - 16, y + 23, meta, 9, "#64748b", anchor="end")


def arrow(x1, y1, x2, y2, kind, dashed=False):
    _, stroke = C[kind]
    dash = ' stroke-dasharray="5,4"' if dashed else ""
    add(f'<line x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" stroke="{stroke}" stroke-width="1.2" '
        f'stroke-opacity="0.9"{dash} marker-end="url(#arrow-{kind})"/>')


def poly(points, kind, dashed=False):
    _, stroke = C[kind]
    dash = ' stroke-dasharray="5,4"' if dashed else ""
    d = "M " + " L ".join(f"{x} {y}" for x, y in points)
    add(f'<path d="{d}" fill="none" stroke="{stroke}" stroke-width="1.2" '
        f'stroke-opacity="0.9"{dash} marker-end="url(#arrow-{kind})"/>')


def pill(x, y, w, h, title, sub, kind):
    fill, stroke = C[kind]
    add(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{h / 2}" fill="#0b1220"/>')
    add(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{h / 2}" fill="{fill}" '
        f'stroke="{stroke}" stroke-width="1.2"/>')
    text(x + w / 2, y + h / 2 - 3, title, 11, "#e2e8f0", anchor="middle", weight="600")
    text(x + w / 2, y + h / 2 + 12, sub, 9, "#94a3b8", anchor="middle")


# ---------------------------------------------------------------- header
text(40, 34, "mercuryland — 系統架構", 20, "#e2e8f0", weight="700")
text(40, 56, f"Rust actix-web + Vue 3 SPA · 單一 SQLite（WAL）· 三個 tokio 任務 · v{VERSION} · "
             f"{RS_COUNT} 個 .rs / {VUE_COUNT} 個 .vue", 10.5, "#64748b")

# ---------------------------------------------------------------- clients
pill(60, 72, 210, 48, "訪客 / 會員", "瀏覽器 · Vue SPA", "ext")
pill(285, 72, 210, 48, "管理員", "設定 · 稽核 · 轉盤廣播", "ext")
pill(536, 298, 190, 42, "Discord 使用者", "斜線指令 /coin /link", "ext")
pill(738, 298, 208, 42, "YouTube 聊天室", "直播留言", "ext")

arrow(165, 120, 165, 150, "ext")
arrow(390, 120, 390, 150, "ext")
text(172, 141, "瀏覽", 9, "#64748b")
text(397, 141, "管理", 9, "#64748b")

# ---------------------------------------------------------------- web experience
container(40, 150, 1360, 150, "WEB EXPERIENCE", "frontend",
          f"web/ · Vue 3 + TypeScript · Vite 7 · vue-router 4 · {WEB_ROUTES} 條路由")

box(60, 178, 280, 52, "SPA 入口",
    ["web/main.ts · App.vue · router.ts", "createWebHistory 路由表"], "frontend")
box(360, 178, 300, 52, "公開頁面",
    ["Welcome · Server · Vod · Penalty", "Wheel · Contact · ToS / Privacy"], "frontend")
box(680, 178, 290, 52, "會員頁面",
    ["Profile · Leaderboard · Link", "/auth/callback"], "frontend")
box(990, 178, 390, 52, "管理頁面",
    ["Setting（設定 · 備份 · 頻道 · 監聽授權）", "Settings/Audit（稽核紀錄檢視）"], "frontend")

arrow(342, 204, 358, 204, "frontend")
arrow(662, 204, 678, 204, "frontend")
arrow(972, 204, 988, 204, "frontend")

box(60, 240, 640, 48, "web/composables/*",
    ["axios 邊界 api()（只走 /v1）· session · viewMode · profile · appVersion"], "frontend")
box(720, 240, 660, 48, "web/components/*",
    [f"{VUE_COUNT} 個 Vue 元件（分頁 · 表格 · 表單 · 圖表 · 彈窗）"], "frontend")

# ---------------------------------------------------------------- web api
container(40, 370, 460, 480, "WEB API", "backend", f"src/webpage/ · {API_ROUTES} 條 /v1 路由")

box(56, 406, 428, 64, "webpage::run",
    ["actix-web 4 · 0.0.0.0:8080",
     "CORS: mercuryland.pp.ua · localhost:5173",
     f"mod.rs 註冊 {API_ROUTES} 條路由 · 交易包裝 with_transaction_value_audited()"], "backend")

chips = [
    ("auth（登入 · 綁定）", ["discord_oauth · google · link", "login · logout · tick"]),
    ("penalty（懲罰）", ["list · detail · insert · update", "update_detail · update_history", "delete"]),
    ("video（VOD）", ["list · insert · update · delete", "metadata · upload"]),
    ("wheel（轉盤）", ["wheel/submit → 抽出懲罰", "寫入 penalty 並廣播 Discord"]),
    ("leaderboard（排行）", ["leaderboard/get", "水星幣前 50 名"]),
    ("profile（個人頁）", ["profile/me", "profile/transactions 金幣存摺"]),
    ("setting（設定）", ["get · set · backup", "data/config.json · 資料庫備份"]),
    ("image（圖片）", ["upload · get", "懲罰／VOD 截圖證據"]),
    ("audit（稽核）", ["list · actors", "logs/ 查詢 · Discord 身分解析"]),
    ("ping", ["/v1/ping（版本 · 狀態）"]),
]
for i, (t, lines) in enumerate(chips):
    col, row = i % 2, i // 2
    box(56 + col * 220, 482 + row * 72, 208, 64, t, lines, "backend",
        title_size=10.5, line_size=9, ls=11.5)

# ---------------------------------------------------------------- community services
container(520, 370, 410, 420, "COMMUNITY SERVICES", "coin", "src/discord/ · src/youtube/ · src/coin/")

box(536, 406, 378, 124, "discord::run（poise + serenity）",
    [f"{DISCORD_TOP} 個頂層指令 · 含子指令共 {DISCORD_TOTAL} 個",
     "/auth · /coin · /link · /unlink · /give · /refund",
     "/purchase（booster · overtime）",
     "/vote（nominate · revoke · deadline · conclude · clear）",
     "/help · 網站登入：Discord OAuth2（/auth 備用）"], "coin",
    title_size=10.5, line_size=9, ls=11.5)

box(536, 542, 378, 94, "coin/（計幣領域）",
    ["config.rs 每日上限 · 每則訊息幣值",
     "youtube.rs 聊天室計幣 · command.rs 指令計幣／購買",
     "→ 寫入 coin_transaction + user"], "coin", title_size=10.5, line_size=9, ls=11.5)

box(536, 648, 378, 118, "youtube::run（每 60 秒輪詢）",
    ["video.rs 查直播狀態 → chat.rs 讀 live chat",
     "→ coin/youtube.rs 計幣入帳",
     "refresh token：data/youtube.secret（admin 授權寫入）",
     "授權失效即停止計幣，不重啟程序"], "coin", title_size=10.5, line_size=9, ls=11.5)

# ---------------------------------------------------------------- external
container(1020, 370, 380, 480, "EXTERNAL INTEGRATIONS", "ext", "第三方")

box(1036, 410, 348, 70, "Google OAuth2",
    ["同一支 OAuth client（YOUTUBE_TOKEN）", "offline refresh token → data/youtube.secret"], "oauth",
    title_size=10.5, line_size=9)
box(1036, 500, 348, 70, "Discord API",
    ["OAuth2 授權 · Bot Gateway", "REST（訊息 · 頻道）"], "ext", title_size=10.5, line_size=9)
box(1036, 590, 348, 70, "YouTube Data API v3",
    ["liveBroadcasts · liveChatMessages", "每 60 秒一次"], "ext", title_size=10.5, line_size=9)
box(1036, 680, 348, 64, "Cloudflare（部署）",
    ["Pages：前端 · Tunnel：api.mercuryland.pp.ua"], "ext", dashed=True,
    title_size=10.5, line_size=9)

# ---------------------------------------------------------------- persistence
container(40, 890, 880, 220, "PERSISTENCE AND AUDIT", "db", "src/database/ · src/audit.rs")

box(56, 926, 420, 86, "SQLite · data/sqlite.db",
    ["WAL · r2d2 連線池（上限 10）",
     "user · coin_transaction · penalty · video",
     "image · config · link_cooldown · migration"], "db", title_size=10.5, line_size=9)
box(492, 926, 412, 86, "audit · src/audit.rs（crate 根）",
    ["logs/YYYY-MM-DD.log → 隔日壓成 .log.gz",
     "maintenance_loop：release_stale → compress → prune",
     "writer 只寫當日 handle（日期變就換檔）"], "db", title_size=10.5, line_size=9)
box(56, 1026, 848, 56, "寫入路徑",
    ["handler → with_transaction_value_audited → commit → audit::record()",
     "database/ 只放 SQL；稽核記錄由 handler 產生（commit 成功後才寫）"], "db",
    title_size=10.5, line_size=9)

# ---------------------------------------------------------------- deprecated
container(940, 890, 460, 220, "已停用 · 2026-11", "dep", "不編譯", dashed=True)
box(956, 926, 428, 86, "匿名頻道（anonymous）",
    ["webpage/anonymous/ · database/anonymous.rs",
     "discord/anonymous.rs · setting/Anonymous.vue",
     "檔案保留供參考，不納入編譯"], "dep", dashed=True, title_size=10.5, line_size=9)

# ---------------------------------------------------------------- arrows
arrow(270, 300, 270, 370, "backend")
text(282, 344, "axios api() · /v1/*", 9, "#34d399")

arrow(631, 340, 631, 370, "coin")
arrow(842, 340, 842, 370, "coin")

# API -> Google OAuth2（走中段上方的空走廊，不穿過社群服務）
poly([(492, 370), (492, 356), (1205, 356), (1205, 410)], "oauth", dashed=True)
text(958, 350, "Google OAuth2 授權流程（admin-only）", 9, "#fb7185")

# services -> external
arrow(914, 468, 1036, 535, "coin")
text(936, 494, "Gateway · REST", 8.5, "#fb923c")
arrow(914, 707, 1036, 625, "coin")
text(936, 674, "Data API v3", 8.5, "#fb923c")

# -> persistence
arrow(270, 850, 270, 890, "db")
text(282, 876, "交易寫入 + 稽核", 8.5, "#a78bfa")
arrow(735, 790, 735, 890, "db")
text(747, 850, "計幣 · 購買 · 稽核", 8.5, "#a78bfa")

# ---------------------------------------------------------------- legend
add('<rect x="40" y="1136" width="1360" height="44" rx="8" fill="rgba(15,23,42,0.6)" '
    'stroke="#1e293b" stroke-width="1"/>')
items = [
    ("frontend", "前端 Vue", False),
    ("backend", "後端 Rust", False),
    ("coin", "社群 / 計幣", False),
    ("db", "資料庫 / 稽核", False),
    ("ext", "外部服務", False),
    ("oauth", "OAuth2 授權流程", True),
    ("dep", "已停用（不編譯）", True),
]
lx = 60
for kind, label, dashed in items:
    fill, stroke = C[kind]
    dash = ' stroke-dasharray="4,3"' if dashed else ""
    add(f'<rect x="{lx}" y="1152" width="14" height="12" rx="3" fill="{fill}" stroke="{stroke}" '
        f'stroke-width="1.2"{dash}/>')
    text(lx + 22, 1162, label, 9.5, "#94a3b8")
    lx += 34 + tw(label, 9.5)

# ---------------------------------------------------------------- assemble
markers = "".join(
    f'<marker id="arrow-{k}" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="6" '
    f'markerHeight="6" orient="auto"><path d="M 0 0 L 10 5 L 0 10 z" fill="{v[1]}"/></marker>'
    for k, v in C.items()
)

svg = f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W} {H}" width="{W}" height="{H}" \
font-family="{FS}">
  <defs>
    <pattern id="grid" width="40" height="40" patternUnits="userSpaceOnUse">
      <path d="M 40 0 L 0 0 0 40" fill="none" stroke="#1e293b" stroke-width="0.5"/>
    </pattern>
    {markers}
  </defs>
  <rect width="{W}" height="{H}" fill="#020617"/>
  <rect width="{W}" height="{H}" fill="url(#grid)"/>
  {chr(10).join("  " + line for line in out)}
</svg>
'''

if warnings:
    print("\n".join(warnings))
    print(f"{len(warnings)} 個版面溢出，未寫出 {OUT.name}；先修文字或加寬方塊。", file=sys.stderr)
    sys.exit(1)

OUT.write_text(svg, encoding="utf-8")
print(f"wrote {OUT.relative_to(ROOT)} ({len(svg)} bytes) · v{VERSION} · {RS_COUNT} .rs / {VUE_COUNT} .vue · "
      f"{API_ROUTES} API 路由 · {WEB_ROUTES} 前端路由 · {DISCORD_TOP}/{DISCORD_TOTAL} 指令")
