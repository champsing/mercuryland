import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@composables/axios", () => ({
    default: { get: vi.fn(), post: vi.fn() },
}));

import api from "@composables/axios";
import {
    amountClass,
    fetchProfileMe,
    fetchProfileTransactions,
    formatCooldown,
    formatTransactionTime,
    PROFILE_PAGE_SIZE,
    transactionLabel,
    unlinkChannel,
    type ProfileMe,
    type ProfileTransaction,
} from "../profile";

const get = api.get as unknown as ReturnType<typeof vi.fn>;
const post = api.post as unknown as ReturnType<typeof vi.fn>;

const me = (): ProfileMe => ({
    discord_id: "2799128311044255024",
    coin: 123,
    display: "水星頻道",
    youtube: {
        id: "UC_test_channel",
        name: "水星頻道",
        thumbnail_url: null,
    },
    sponsor: false,
    link_cooldown_remaining_secs: 5400,
});

const transaction = (id = 1): ProfileTransaction => ({
    id,
    action: "earn",
    amount: 2,
    balance: 124,
    source: "youtube:live_chat",
    extra: { is_sponsor: true },
    created_at: "2026-12-19T19:00:00Z",
});

describe("fetchProfileMe", () => {
    beforeEach(() => {
        get.mockReset();
    });

    it("requests /v1/profile/me and returns the body", async () => {
        get.mockResolvedValue({ data: me() });

        const profile = await fetchProfileMe();

        expect(get).toHaveBeenCalledWith("/v1/profile/me");
        expect(profile).toEqual(me());
    });
});

describe("fetchProfileTransactions", () => {
    beforeEach(() => {
        get.mockReset();
    });

    it("passes limit and offset as params and reads the total from the header", async () => {
        get.mockResolvedValue({
            data: [transaction()],
            headers: { "x-total-count": "42" },
        });

        const page = await fetchProfileTransactions(PROFILE_PAGE_SIZE, 20);

        expect(get).toHaveBeenCalledWith("/v1/profile/transactions", {
            params: { limit: PROFILE_PAGE_SIZE, offset: 20 },
        });
        expect(page.items).toHaveLength(1);
        expect(page.total).toBe(42);
    });

    it("falls back to offset + item count when the header is missing", async () => {
        get.mockResolvedValue({
            data: [transaction(1), transaction(2)],
            headers: {},
        });

        const page = await fetchProfileTransactions(PROFILE_PAGE_SIZE, 40);

        expect(page.items).toHaveLength(2);
        expect(page.total).toBe(42);
    });

    it("falls back to the item count on the first page", async () => {
        get.mockResolvedValue({ data: [transaction()], headers: {} });

        const page = await fetchProfileTransactions(PROFILE_PAGE_SIZE, 0);

        expect(page.total).toBe(1);
    });

    it("keeps a zero total from the header", async () => {
        get.mockResolvedValue({ data: [], headers: { "x-total-count": "0" } });

        const page = await fetchProfileTransactions(PROFILE_PAGE_SIZE, 0);

        expect(page.items).toEqual([]);
        expect(page.total).toBe(0);
    });
});

describe("unlinkChannel", () => {
    beforeEach(() => {
        post.mockReset();
    });

    it("posts to /v1/link/unlink", async () => {
        post.mockResolvedValue({ data: { unlinked: true } });

        await unlinkChannel();

        expect(post).toHaveBeenCalledWith("/v1/link/unlink");
    });
});

describe("transactionLabel", () => {
    it("maps known actions to Traditional Chinese labels", () => {
        expect(transactionLabel("earn")).toBe("聊天賺幣");
        expect(transactionLabel("purchase_booster")).toBe("購買加倍卡");
        expect(transactionLabel("purchase_overtime")).toBe("購買加班台");
        expect(transactionLabel("adjust")).toBe("管理員調整");
    });

    it("keeps unknown actions as the raw string", () => {
        expect(transactionLabel("future_action")).toBe("future_action");
        expect(transactionLabel("")).toBe("");
    });
});

describe("amountClass", () => {
    it("returns the brand teal for positive amounts", () => {
        expect(amountClass(1)).toBe("text-[#5bc6a1]");
    });

    it("returns rose for negative amounts", () => {
        expect(amountClass(-1)).toBe("text-rose-300");
    });

    it("returns a neutral class for zero", () => {
        expect(amountClass(0)).toBe("text-zinc-300");
    });
});

describe("formatCooldown", () => {
    it("returns an empty string for null, zero and negative input", () => {
        expect(formatCooldown(null)).toBe("");
        expect(formatCooldown(0)).toBe("");
        expect(formatCooldown(-5)).toBe("");
    });

    it("formats minutes only under an hour", () => {
        expect(formatCooldown(600)).toBe("10 分");
        expect(formatCooldown(59)).toBe("0 分");
    });

    it("formats hours and minutes above an hour", () => {
        expect(formatCooldown(5400)).toBe("1 小時 30 分");
        expect(formatCooldown(3600)).toBe("1 小時 0 分");
        expect(formatCooldown(7200)).toBe("2 小時 0 分");
    });
});

describe("formatTransactionTime", () => {
    it("formats an RFC 3339 timestamp as a local YYYY-MM-DD HH:mm", () => {
        // Built from a local Date so the expectation holds in any timezone:
        // the ISO string round-trips through UTC back to the same fields.
        const date = new Date(2026, 11, 19, 3, 5);
        expect(formatTransactionTime(date.toISOString())).toBe(
            "2026-12-19 03:05",
        );
    });

    it("returns the input unchanged when it is not a valid date", () => {
        expect(formatTransactionTime("not a date")).toBe("not a date");
    });
});
