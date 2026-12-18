/**
 * Shared helpers for the `/link/result` page, which the backend OAuth
 * callbacks redirect to with `status`, `reason`, `channel` and (for the
 * YouTube listener authorization flow) `listener` query params.
 */

export interface LinkResultQuery {
    status: string | null;
    reason: string | null;
    channel: string | null;
    /** `"1"` when the result belongs to the YouTube listener authorization. */
    listener: string | null;
}

/** Flatten a query value (possibly an array) down to its first string. */
function firstString(value: unknown): string | null {
    const candidate = Array.isArray(value) ? value[0] : value;
    return typeof candidate === "string" && candidate !== "" ? candidate : null;
}

/** Parse the `status` / `reason` / `channel` / `listener` values out of a query object. */
export function parseLinkResultQuery(
    query: Record<string, unknown>,
): LinkResultQuery {
    return {
        status: firstString(query.status),
        reason: firstString(query.reason),
        channel: firstString(query.channel),
        listener: firstString(query.listener),
    };
}

/** Whether the link flow succeeded. */
export function isLinkSuccess(status: string | null): boolean {
    return status === "ok";
}

/** Whether the result belongs to the YouTube listener authorization flow. */
export function isListenerResult(query: LinkResultQuery): boolean {
    return query.listener === "1";
}

/**
 * Map a failure `reason` reported by the backend callbacks to a
 * Traditional Chinese message; unknown reasons fall back to a generic one.
 */
export function linkResultMessage(reason: string | null): string {
    switch (reason) {
        case "no_youtube_connection":
            return "在您的 Discord 帳號上找不到已連結的 YouTube。請先在 Discord 使用者設定 → 連結 頁面綁定 YouTube 帳號，再重新嘗試。";
        case "no_channel":
            return "找不到您 Google 帳號旗下的 YouTube 頻道。請先於 YouTube 建立頻道，或更換其他 Google 帳號再試一次。";
        case "no_refresh_token":
            return "Google 沒有回傳長期權杖（refresh token）。請重新嘗試授權，並確認您在授權頁上同意了存取要求；若問題持續請聯絡管理員。";
        case "exchange_failed":
            return "授權交換失敗，請稍後再試。";
        case "link_failed":
            return "連結時發生錯誤，請稍後再試；若問題持續請聯絡管理員。";
        case "cooldown":
            return "2 小時內只能綁定一次，請稍後再試。";
        default:
            return "連結失敗，請稍後再試。";
    }
}
