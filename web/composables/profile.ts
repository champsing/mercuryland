import api from "@composables/axios";

/** Rows per request. The transactions card loads further pages on demand. */
export const PROFILE_PAGE_SIZE = 20;

/** `GET /v1/profile/me` response body. */
export interface ProfileMe {
    /** Discord user ID as a string: it exceeds JavaScript's safe integers. */
    discord_id: string;
    coin: number;
    display: string;
    /** The YouTube channel bound to the Discord account, if any. */
    youtube: {
        id: string;
        name: string;
        /** Channel thumbnail URL from the YouTube Data API, `null` when the
         *  backend has not populated it yet (the field is being added in
         *  parallel and may be absent on older responses). */
        thumbnail_url: string | null;
    } | null;
    /** Whether the viewer is a YouTube 頻道會員 (channel member) of the bound
     *  channel, granting the sponsor earn rates shown on the coin card. */
    sponsor: boolean;
    /** Seconds left in the binding cooldown, `null` when none is running or
     *  the account has never linked. */
    link_cooldown_remaining_secs: number | null;
}

/** One `coin_transaction` row in API shape (`GET /v1/profile/transactions`). */
export interface ProfileTransaction {
    id: number;
    action: string;
    /** Signed balance delta; `balance` is the balance after the change. */
    amount: number;
    balance: number;
    source: string;
    extra: Record<string, unknown> | null;
    /** RFC 3339 timestamp, e.g. `2026-12-19T19:00:00Z`. */
    created_at: string;
}

export interface ProfileTransactionPage {
    items: ProfileTransaction[];
    total: number;
}

/** Fetch the logged-in user's profile (coin balance, binding, cooldown). */
export async function fetchProfileMe(): Promise<ProfileMe> {
    const response = await api.get<ProfileMe>("/v1/profile/me");
    return response.data;
}

/** Fetch one page of the logged-in user's coin transactions, newest first. */
export async function fetchProfileTransactions(
    limit: number,
    offset: number,
): Promise<ProfileTransactionPage> {
    const response = await api.get<ProfileTransaction[]>(
        "/v1/profile/transactions",
        { params: { limit, offset } },
    );

    const items = response.data;
    const totalHeader = response.headers?.["x-total-count"];
    // The API reports the full row count in `X-Total-Count`; when a proxy
    // strips it, fall back to the rows seen so far so paging still works.
    const total =
        totalHeader == null ? offset + items.length : Number(totalHeader);

    return { items, total };
}

/** Clear the logged-in user's YouTube channel binding (`POST
 *  /v1/link/unlink`, same semantics as the Discord `/unlink` command). */
export async function unlinkChannel(): Promise<void> {
    await api.post("/v1/link/unlink");
}

/** Display label per ledger action; unknown actions keep the raw string. */
const ACTION_LABELS: Record<string, string> = {
    earn: "聊天賺幣",
    purchase_booster: "購買加倍卡",
    purchase_overtime: "購買加班台",
    adjust: "管理員調整",
};

export function transactionLabel(action: string): string {
    return ACTION_LABELS[action] ?? action;
}

/** Tailwind text colour for a signed amount: brand teal in, rose out, neutral 0. */
export function amountClass(amount: number): string {
    if (amount > 0) return "text-[#5bc6a1]";
    if (amount < 0) return "text-rose-300";
    return "text-zinc-300";
}

/** Humanize a cooldown length: `X 小時 Y 分`, or `Y 分` under an hour, or an
 *  empty string when no cooldown is running. */
export function formatCooldown(seconds: number | null): string {
    if (seconds == null || seconds <= 0) return "";
    const hours = Math.floor(seconds / 3600);
    const minutes = Math.floor((seconds % 3600) / 60);
    if (hours > 0) return `${hours} 小時 ${minutes} 分`;
    return `${minutes} 分`;
}

/** Format an RFC 3339 timestamp as a local `YYYY-MM-DD HH:mm`. Invalid input
 *  comes back unchanged so one bad row cannot blank out the whole list. */
export function formatTransactionTime(iso: string): string {
    const date = new Date(iso);
    if (Number.isNaN(date.getTime())) return iso;
    const pad = (value: number) => String(value).padStart(2, "0");
    return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
}
