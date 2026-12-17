import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@composables/axios", () => ({
    default: { get: vi.fn() },
}));

import api from "@composables/axios";
import {
    actorLabel,
    AUDIT_PAGE_SIZE,
    auditRangeQuery,
    fetchActorProfiles,
    fetchAuditPage,
    type AuditQuery,
    type AuditRecord,
} from "../audit";

const get = api.get as unknown as ReturnType<typeof vi.fn>;

const record = (action = "login"): AuditRecord => ({
    schema: 1,
    time: "2026-11-30T12:34:56+08:00",
    category: "auth",
    actor: { kind: "discord", id: "123456789" },
    action,
});

describe("fetchAuditPage", () => {
    beforeEach(() => {
        get.mockReset();
    });

    it("passes the query as params and reads the total from the header", async () => {
        get.mockResolvedValue({
            data: [record()],
            headers: { "x-total-count": "42" },
        });

        const query: AuditQuery = {
            from: "2026-11-01",
            to: "2026-11-30",
            category: "auth",
            actor: "discord:123456789",
            action: "login",
            limit: AUDIT_PAGE_SIZE,
            offset: 0,
        };
        const page = await fetchAuditPage(query);

        expect(get).toHaveBeenCalledWith("/v1/audit/list", {
            params: query,
        });
        expect(page.items).toHaveLength(1);
        expect(page.total).toBe(42);
    });

    it("falls back to offset + item count when the header is missing", async () => {
        get.mockResolvedValue({
            data: [record("penalty.create"), record("penalty.delete")],
            headers: {},
        });

        const query: AuditQuery = {
            from: "2026-11-01",
            to: "2026-11-30",
            limit: AUDIT_PAGE_SIZE,
            offset: 200,
        };
        const page = await fetchAuditPage(query);

        expect(get).toHaveBeenCalledWith("/v1/audit/list", {
            params: query,
        });
        expect(page.total).toBe(202);
    });

    it("treats a missing offset as zero in the fallback total", async () => {
        get.mockResolvedValue({
            data: [record()],
            headers: {},
        });

        const page = await fetchAuditPage({
            from: "2026-11-30",
            to: "2026-11-30",
        });

        expect(page.total).toBe(1);
    });

    it("keeps a zero total from the header", async () => {
        get.mockResolvedValue({
            data: [],
            headers: { "x-total-count": "0" },
        });

        const page = await fetchAuditPage({
            from: "2026-11-30",
            to: "2026-11-30",
        });

        expect(page.items).toEqual([]);
        expect(page.total).toBe(0);
    });
});

describe("fetchActorProfiles", () => {
    beforeEach(() => {
        get.mockReset();
    });

    it("requests Discord and YouTube IDs separately and maps platform keys", async () => {
        get.mockResolvedValue({
            data: [
                {
                    platform: "discord",
                    id: "42",
                    handle: "logic_f",
                    avatar_url: "https://cdn.example/42.png",
                },
                {
                    platform: "youtube",
                    id: "UCabc",
                    handle: "Some Channel",
                    avatar_url: "https://yt.example/abc.png",
                },
            ],
        });

        const profiles = await fetchActorProfiles(
            ["42", "42", "abc"],
            ["UCabc", "UCabc", ""],
        );

        expect(get).toHaveBeenCalledWith("/v1/audit/actors", {
            params: { ids: "42", youtube: "UCabc" },
        });
        expect(profiles).toEqual({
            "discord:42": {
                platform: "discord",
                id: "42",
                handle: "logic_f",
                avatarUrl: "https://cdn.example/42.png",
            },
            "youtube:UCabc": {
                platform: "youtube",
                id: "UCabc",
                handle: "Some Channel",
                avatarUrl: "https://yt.example/abc.png",
            },
        });
    });

    it("skips the request when nothing needs resolving", async () => {
        const profiles = await fetchActorProfiles(["abc"], [""]);

        expect(get).not.toHaveBeenCalled();
        expect(profiles).toEqual({});
    });
});

describe("actorLabel", () => {
    it("labels system actors as 系統：<id>", () => {
        expect(actorLabel("system", "youtube_listener")).toBe(
            "系統：youtube_listener",
        );
    });

    it("falls back to 系統 when a system actor has no id", () => {
        expect(actorLabel("system", "")).toBe("系統");
    });

    it("keeps kind:id for other kinds and bare kind without an id", () => {
        expect(actorLabel("admin", "123456789")).toBe("admin:123456789");
        expect(actorLabel("discord", "42")).toBe("discord:42");
        expect(actorLabel("youtube", "UCabc")).toBe("youtube:UCabc");
        expect(actorLabel("discord", "")).toBe("discord");
    });
});

describe("auditRangeQuery", () => {
    const today = new Date(2026, 11, 4);

    it("falls back to today when the range is empty or invalid", () => {
        expect(auditRangeQuery(null, today)).toEqual({
            from: "2026-12-04",
            to: "2026-12-04",
        });
        expect(auditRangeQuery({ start: null, end: null }, today)).toEqual({
            from: "2026-12-04",
            to: "2026-12-04",
        });
        expect(
            auditRangeQuery({ start: new Date("invalid"), end: null }, today),
        ).toEqual({ from: "2026-12-04", to: "2026-12-04" });
    });

    it("sorts a reversed range ascending", () => {
        expect(
            auditRangeQuery(
                { start: new Date(2026, 10, 30), end: new Date(2026, 10, 1) },
                today,
            ),
        ).toEqual({ from: "2026-11-01", to: "2026-11-30" });
    });

    it("treats a one-ended selection as a single day", () => {
        const day = new Date(2026, 10, 30);
        expect(auditRangeQuery({ start: day, end: null }, today)).toEqual({
            from: "2026-11-30",
            to: "2026-11-30",
        });
        expect(auditRangeQuery({ start: null, end: day }, today)).toEqual({
            from: "2026-11-30",
            to: "2026-11-30",
        });
    });
});
