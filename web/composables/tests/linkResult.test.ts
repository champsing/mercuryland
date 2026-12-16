import { describe, expect, it } from "vitest";
import {
    isLinkSuccess,
    linkResultMessage,
    parseLinkResultQuery,
} from "../linkResult";

describe("parseLinkResultQuery", () => {
    it("extracts status, reason and channel", () => {
        expect(
            parseLinkResultQuery({
                status: "ok",
                reason: null,
                channel: "UC_x5XG1OV2P6uZZ5FSM9Ttw",
            }),
        ).toEqual({
            status: "ok",
            reason: null,
            channel: "UC_x5XG1OV2P6uZZ5FSM9Ttw",
        });
    });

    it("normalizes missing values to null", () => {
        expect(parseLinkResultQuery({})).toEqual({
            status: null,
            reason: null,
            channel: null,
        });
    });

    it("treats empty strings as missing", () => {
        expect(parseLinkResultQuery({ status: "", channel: "" })).toEqual({
            status: null,
            reason: null,
            channel: null,
        });
    });

    it("takes the first value when a parameter is an array", () => {
        expect(
            parseLinkResultQuery({ channel: ["UC_first", "UC_second"] })
                .channel,
        ).toBe("UC_first");
    });

    it("ignores non-string values", () => {
        expect(parseLinkResultQuery({ status: 42 }).status).toBeNull();
    });
});

describe("isLinkSuccess", () => {
    it("is true only for the ok status", () => {
        expect(isLinkSuccess("ok")).toBe(true);
        expect(isLinkSuccess("error")).toBe(false);
        expect(isLinkSuccess(null)).toBe(false);
    });
});

describe("linkResultMessage", () => {
    it("maps no_youtube_connection to a Discord hint", () => {
        expect(linkResultMessage("no_youtube_connection")).toContain(
            "Discord 使用者設定",
        );
    });

    it("maps no_channel to a Google channel hint", () => {
        expect(linkResultMessage("no_channel")).toContain("YouTube 頻道");
    });

    it("maps exchange_failed to a retry hint", () => {
        expect(linkResultMessage("exchange_failed")).toContain("授權交換失敗");
    });

    it("maps link_failed to a generic failure hint", () => {
        expect(linkResultMessage("link_failed")).toContain("連結時發生錯誤");
    });

    it("falls back to a generic message for unknown or missing reasons", () => {
        expect(linkResultMessage("something_else")).toContain("連結失敗");
        expect(linkResultMessage(null)).toContain("連結失敗");
    });
});
