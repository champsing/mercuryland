import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@composables/axios", () => ({
    default: { post: vi.fn() },
}));

import api from "@composables/axios";
import {
    fetchVodMetadata,
    normalizeVideoLink,
    parseMetadataDuration,
    secondsToTimeDate,
} from "../vodMetadata";

const post = api.post as unknown as ReturnType<typeof vi.fn>;

describe("normalizeVideoLink", () => {
    it("keeps a bare video code untouched", () => {
        expect(normalizeVideoLink("mCW9abcdefg")).toBe("mCW9abcdefg");
        expect(normalizeVideoLink("  mCW9abcdefg  ")).toBe("mCW9abcdefg");
    });

    it("extracts the code from the URL shapes admins actually paste", () => {
        const code = "dQw4w9WgXcQ";
        expect(
            normalizeVideoLink(`https://www.youtube.com/watch?v=${code}`),
        ).toBe(code);
        expect(
            normalizeVideoLink(`https://www.youtube.com/watch?v=${code}&t=42s`),
        ).toBe(code);
        expect(normalizeVideoLink(`https://youtu.be/${code}?si=abc`)).toBe(
            code,
        );
        expect(normalizeVideoLink(`https://www.youtube.com/live/${code}`)).toBe(
            code,
        );
        expect(
            normalizeVideoLink(`https://www.youtube.com/shorts/${code}`),
        ).toBe(code);
    });

    it("returns trimmed input when it recognizes nothing", () => {
        expect(normalizeVideoLink("  not a link  ")).toBe("not a link");
        expect(normalizeVideoLink("")).toBe("");
    });
});

describe("parseMetadataDuration", () => {
    it("parses M:SS and H:MM:SS", () => {
        expect(parseMetadataDuration("3:34")).toBe(214);
        expect(parseMetadataDuration("1:23:45")).toBe(5025);
        expect(parseMetadataDuration("0:00:07")).toBe(7);
    });

    it("returns null for missing or unparseable values", () => {
        expect(parseMetadataDuration(null)).toBeNull();
        expect(parseMetadataDuration(undefined)).toBeNull();
        expect(parseMetadataDuration("")).toBeNull();
        expect(parseMetadataDuration("PT3M12S")).toBeNull();
    });
});

describe("secondsToTimeDate", () => {
    it("anchors the duration at local midnight", () => {
        const date = secondsToTimeDate(5025);

        expect(date.getHours()).toBe(1);
        expect(date.getMinutes()).toBe(23);
        expect(date.getSeconds()).toBe(45);
    });

    it("clamps negative input to midnight", () => {
        const date = secondsToTimeDate(-30);

        expect(date.getHours()).toBe(0);
        expect(date.getMinutes()).toBe(0);
        expect(date.getSeconds()).toBe(0);
    });
});

describe("fetchVodMetadata", () => {
    beforeEach(() => {
        post.mockReset();
    });

    it("posts the normalized code and maps the response", async () => {
        post.mockResolvedValue({
            data: {
                title: "  深夜直播  ",
                date: "2026-11-30T12:00:00-08:00",
                duration: "2:05:09",
            },
        });

        const metadata = await fetchVodMetadata(
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
        );

        expect(post).toHaveBeenCalledWith("/api/video/metadata", {
            url: "dQw4w9WgXcQ",
        });
        expect(metadata).toEqual({
            link: "dQw4w9WgXcQ",
            title: "深夜直播",
            date: "2026-11-30T12:00:00-08:00",
            durationSeconds: 7509,
        });
    });

    it("leaves unknown fields null", async () => {
        post.mockResolvedValue({ data: { title: "Only a title" } });

        const metadata = await fetchVodMetadata("dQw4w9WgXcQ");

        expect(metadata.title).toBe("Only a title");
        expect(metadata.date).toBeNull();
        expect(metadata.durationSeconds).toBeNull();
    });

    it("rejects a blank code without calling the API", async () => {
        await expect(fetchVodMetadata("   ")).rejects.toThrow(
            "請先輸入 YouTube 連結代碼",
        );
        expect(post).not.toHaveBeenCalled();
    });
});
