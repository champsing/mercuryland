import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@composables/axios", () => ({
    default: { get: vi.fn() },
}));

import api from "@composables/axios";
import { BASE_URL } from "../utils";
import {
    fetchPenaltyDetail,
    fetchPenaltyPage,
    formatDetailHtml,
    loadAllPenalties,
    PENALTY_PAGE_SIZE,
    stateColor,
    stateString,
    statusOf,
    type PenItem,
} from "../penalty";

const get = api.get as unknown as ReturnType<typeof vi.fn>;

const penalty = (id: number): PenItem => ({
    id,
    date: "2025-01-01",
    name: `Penalty ${id}`,
    detail: "",
    state: 0,
    history: [],
});

describe("statusOf", () => {
    it("returns the matching status object", () => {
        expect(statusOf("未生效")).toEqual({
            color: "#6d8581",
            name: "未生效",
        });
    });

    it("returns undefined for an unknown status", () => {
        expect(statusOf("不存在")).toBeUndefined();
    });
});

describe("stateString", () => {
    it("maps every known state", () => {
        expect(stateString(0)).toBe("未生效");
        expect(stateString(1)).toBe("未完成");
        expect(stateString(2)).toBe("進行中");
        expect(stateString(3)).toBe("勉強過");
        expect(stateString(4)).toBe("已完成");
    });

    it("falls back to 未知 for out-of-range states", () => {
        expect(stateString(99)).toBe("未知");
        expect(stateString(-1)).toBe("未知");
    });
});

describe("stateColor", () => {
    it("returns the raw color for each state", () => {
        expect(stateColor(0, "raw")).toBe("#7a938f");
        expect(stateColor(4, "raw")).toBe("#84cc16");
    });

    it("returns the bg/text classes", () => {
        expect(stateColor(1, "bg")).toBe("bg-b91c1c");
        expect(stateColor(2, "text")).toBe("text-f59e0b");
    });

    it("falls back to the first color for an out-of-range state", () => {
        expect(stateColor(99, "raw")).toBe("#7a938f");
    });
});

describe("formatDetailHtml", () => {
    const base = BASE_URL.replace(/\/$/, "");

    it("returns an empty string for empty input", () => {
        expect(formatDetailHtml(undefined)).toBe("");
        expect(formatDetailHtml("")).toBe("");
    });

    it("rewrites relative image srcs to absolute urls", () => {
        expect(formatDetailHtml('<img src="/api/image/abc">')).toBe(
            `<img src="${base}/api/image/abc" loading="lazy" decoding="async">`,
        );
    });

    it("preserves the quote style of the original src", () => {
        expect(formatDetailHtml("<img src='/api/image/abc'>")).toBe(
            `<img src='${base}/api/image/abc' loading="lazy" decoding="async">`,
        );
    });

    it("leaves non-image srcs untouched", () => {
        expect(formatDetailHtml('<img src="/other/path">')).toBe(
            '<img src="/other/path" loading="lazy" decoding="async">',
        );
    });

    it("does not duplicate loading or decoding attributes", () => {
        expect(
            formatDetailHtml(
                '<img src="/api/image/abc" loading="eager" decoding="sync">',
            ),
        ).toBe(
            `<img src="${base}/api/image/abc" loading="eager" decoding="sync">`,
        );
    });

    it("keeps self-closing image tags valid", () => {
        expect(formatDetailHtml('<img src="/api/image/abc"/>')).toBe(
            `<img src="${base}/api/image/abc" loading="lazy" decoding="async" />`,
        );
    });

    it("does not truncate a tag when a quoted attribute contains >", () => {
        expect(
            formatDetailHtml('<img src="/api/image/abc" alt="血量 > 50">'),
        ).toBe(
            `<img src="${base}/api/image/abc" alt="血量 > 50" loading="lazy" decoding="async">`,
        );
    });

    it("does not treat data-loading as the loading attribute", () => {
        expect(
            formatDetailHtml(
                '<img src="/api/image/abc" data-loading="partial">',
            ),
        ).toBe(
            `<img src="${base}/api/image/abc" data-loading="partial" loading="lazy" decoding="async">`,
        );
    });
});

describe("fetchPenaltyPage", () => {
    beforeEach(() => {
        get.mockReset();
    });

    it("requests a page and reads the total from the header", async () => {
        get.mockResolvedValue({
            data: [penalty(1), penalty(2)],
            headers: { "x-total-count": "3" },
        });

        const page = await fetchPenaltyPage(2, 2);

        expect(get).toHaveBeenCalledWith("/api/penalty/list", {
            params: { limit: 2, offset: 2 },
        });
        expect(page.items).toHaveLength(2);
        expect(page.total).toBe(3);
    });

    it("returns null total when the header is missing", async () => {
        get.mockResolvedValue({ data: [penalty(1)], headers: {} });

        const page = await fetchPenaltyPage(5);

        expect(get).toHaveBeenCalledWith("/api/penalty/list", {
            params: { limit: PENALTY_PAGE_SIZE, offset: 5 },
        });
        expect(page.total).toBeNull();
    });
});

describe("fetchPenaltyDetail", () => {
    beforeEach(() => {
        get.mockReset();
    });

    it("requests a single penalty and returns its data", async () => {
        get.mockResolvedValue({ data: penalty(7) });

        const detail = await fetchPenaltyDetail(7);

        expect(get).toHaveBeenCalledWith("/api/penalty/detail/7");
        expect(detail.id).toBe(7);
    });
});

describe("loadAllPenalties", () => {
    beforeEach(() => {
        get.mockReset();
    });

    it("loads every page and reports each one", async () => {
        get.mockResolvedValueOnce({
            data: [penalty(1), penalty(2)],
            headers: { "x-total-count": "3" },
        }).mockResolvedValueOnce({
            data: [penalty(3)],
            headers: { "x-total-count": "3" },
        });

        const pages: PenItem[][] = [];
        const all = await loadAllPenalties((items) => pages.push(items));

        expect(get).toHaveBeenNthCalledWith(1, "/api/penalty/list", {
            params: { limit: PENALTY_PAGE_SIZE, offset: 0 },
        });
        expect(get).toHaveBeenNthCalledWith(2, "/api/penalty/list", {
            params: { limit: PENALTY_PAGE_SIZE, offset: 2 },
        });
        expect(all.map((item) => item.id)).toEqual([1, 2, 3]);
        expect(pages).toHaveLength(2);
    });

    it("stops when the server returns an empty page", async () => {
        get.mockResolvedValueOnce({
            data: [penalty(1)],
            headers: { "x-total-count": "5" },
        }).mockResolvedValueOnce({
            data: [],
            headers: { "x-total-count": "5" },
        });

        const all = await loadAllPenalties(() => {});

        expect(all.map((item) => item.id)).toEqual([1]);
        expect(get).toHaveBeenCalledTimes(2);
    });

    it("keeps paging with an unknown total until a short page", async () => {
        get.mockResolvedValueOnce({
            data: [penalty(1), penalty(2)],
            headers: {},
        }).mockResolvedValueOnce({
            data: [penalty(3)],
            headers: {},
        });

        const all = await loadAllPenalties(() => {}, 2);

        expect(all.map((item) => item.id)).toEqual([1, 2, 3]);
        expect(get).toHaveBeenNthCalledWith(1, "/api/penalty/list", {
            params: { limit: 2, offset: 0 },
        });
        expect(get).toHaveBeenNthCalledWith(2, "/api/penalty/list", {
            params: { limit: 2, offset: 2 },
        });
        expect(get).toHaveBeenCalledTimes(2);
    });
});
