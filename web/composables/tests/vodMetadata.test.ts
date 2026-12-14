import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@composables/axios", () => ({
    default: { post: vi.fn() },
}));

import { ref } from "vue";
import api from "@composables/axios";
import {
    DUPLICATE_LINK_MESSAGE,
    EMPTY_LINK_MESSAGE,
    METADATA_FAILED_MESSAGE,
    applyVodMetadata,
    describeVodSaveError,
    durationToTimeDate,
    fetchVodMetadata,
    normalizeVideoLink,
    parseMetadataDuration,
    secondsToTimeDate,
    timeDateToHMS,
    useVodMetadataAutofill,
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

        expect(post).toHaveBeenCalledWith(
            "/api/video/metadata",
            { url: "dQw4w9WgXcQ" },
            { signal: undefined, timeout: undefined },
        );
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

describe("durationToTimeDate", () => {
    it("parses a stored H:MM:SS duration", () => {
        const value = durationToTimeDate("00:10:00");

        expect(value?.getHours()).toBe(0);
        expect(value?.getMinutes()).toBe(10);
        expect(value?.getSeconds()).toBe(0);
    });

    it("accepts the M:SS shape the metadata endpoint emits", () => {
        const value = durationToTimeDate("3:34");

        expect(value?.getMinutes()).toBe(3);
        expect(value?.getSeconds()).toBe(34);
    });

    it("returns null for missing or unparseable input", () => {
        expect(durationToTimeDate(null)).toBeNull();
        expect(durationToTimeDate("")).toBeNull();
        expect(durationToTimeDate("PT3M12S")).toBeNull();
    });
});

describe("timeDateToHMS", () => {
    it("round-trips through durationToTimeDate", () => {
        const value = durationToTimeDate("02:15:30");

        expect(value).not.toBeNull();
        expect(timeDateToHMS(value as Date)).toBe("02:15:30");
    });
});

describe("applyVodMetadata", () => {
    it("always takes the code and only overwrites reported fields", () => {
        const target = {
            link: "old",
            title: "舊標題",
            date: null as Date | null,
        };

        applyVodMetadata(
            {
                link: "new",
                title: null,
                date: null,
                durationSeconds: null,
            },
            target,
        );

        expect(target.link).toBe("new");
        expect(target.title).toBe("舊標題");
        expect(target.date).toBeNull();
    });

    it("parses the upload date and ignores an unparseable one", () => {
        const target = { link: "", title: "", date: null as Date | null };
        applyVodMetadata(
            {
                link: "code",
                title: "標題",
                date: "2026-11-30T12:00:00Z",
                durationSeconds: 10,
            },
            target,
        );
        expect(target.date?.getUTCFullYear()).toBe(2026);

        const broken = { link: "", title: "", date: null as Date | null };
        applyVodMetadata(
            {
                link: "code",
                title: "標題",
                date: "not-a-date",
                durationSeconds: null,
            },
            broken,
        );
        expect(broken.date).toBeNull();
    });
});

describe("describeVodSaveError", () => {
    it("maps 409 to the duplicate-code message", () => {
        const conflict = { isAxiosError: true, response: { status: 409 } };

        expect(describeVodSaveError(conflict, "備援訊息")).toBe(
            DUPLICATE_LINK_MESSAGE,
        );
    });

    it("falls back for anything else", () => {
        expect(describeVodSaveError(new Error("boom"), "備援訊息")).toBe(
            "備援訊息",
        );
        expect(
            describeVodSaveError(
                { isAxiosError: true, response: { status: 500 } },
                "備援訊息",
            ),
        ).toBe("備援訊息");
    });
});

describe("useVodMetadataAutofill", () => {
    const setup = (link = "dQw4w9WgXcQ") => {
        const form = { link, title: "", date: null as Date | null };
        const duration = ref<Date | null>(null);
        const error = ref<string | null>(null);
        const success = ref<string | null>(null);
        const autofill = useVodMetadataAutofill({
            form,
            duration,
            error,
            success,
            successMessage: "已更新",
        });

        return { form, duration, error, success, autofill };
    };

    beforeEach(() => {
        post.mockReset();
        vi.spyOn(console, "error").mockImplementation(() => {});
    });

    it("refuses a blank code without calling the API", async () => {
        const { error, autofill } = setup("   ");

        await autofill.refetch();

        expect(error.value).toBe(EMPTY_LINK_MESSAGE);
        expect(post).not.toHaveBeenCalled();
    });

    it("fills the form, the duration and the success line", async () => {
        post.mockResolvedValue({
            data: {
                title: " 新標題 ",
                date: "2026-11-30T12:00:00Z",
                duration: "2:05:09",
            },
        });
        const { form, duration, success, autofill } = setup(
            "https://youtu.be/dQw4w9WgXcQ",
        );

        await autofill.refetch();

        expect(form.link).toBe("dQw4w9WgXcQ");
        expect(form.title).toBe("新標題");
        expect(form.date?.getUTCFullYear()).toBe(2026);
        expect(duration.value?.getHours()).toBe(2);
        expect(duration.value?.getMinutes()).toBe(5);
        expect(success.value).toBe("已更新");
        expect(autofill.isFetching.value).toBe(false);

        autofill.cancel();
    });

    it("ignores a second click while a scrape is in flight", async () => {
        let resolveRequest: (value: unknown) => void = () => {};
        post.mockImplementation(
            () =>
                new Promise((resolve) => {
                    resolveRequest = resolve;
                }),
        );
        const { autofill } = setup();

        const first = autofill.refetch();
        await autofill.refetch();

        expect(post).toHaveBeenCalledTimes(1);

        resolveRequest({ data: { title: "t" } });
        await first;
        autofill.cancel();
    });

    it("surfaces a scrape failure", async () => {
        post.mockRejectedValue(new Error("network"));
        const { error, autofill } = setup();

        await autofill.refetch();

        expect(error.value).toBe(METADATA_FAILED_MESSAGE);
        expect(autofill.isFetching.value).toBe(false);
    });

    it("drops a response that lands after cancel()", async () => {
        let resolveRequest: (value: unknown) => void = () => {};
        post.mockImplementation(
            () =>
                new Promise((resolve) => {
                    resolveRequest = resolve;
                }),
        );
        const { form, success, autofill } = setup();

        const pending = autofill.refetch();
        autofill.cancel();
        resolveRequest({ data: { title: "stale" } });
        await pending;

        expect(form.title).toBe("");
        expect(success.value).toBeNull();
        expect(autofill.isFetching.value).toBe(false);
    });
});
