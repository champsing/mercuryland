import { describe, expect, it } from "vitest";
import {
    isLinkSuccess,
    isListenerResult,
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
            listener: null,
        });
    });

    it("extracts the listener flag", () => {
        expect(parseLinkResultQuery({ status: "ok", listener: "1" })).toEqual({
            status: "ok",
            reason: null,
            channel: null,
            listener: "1",
        });
    });

    it("normalizes missing values to null", () => {
        expect(parseLinkResultQuery({})).toEqual({
            status: null,
            reason: null,
            channel: null,
            listener: null,
        });
    });

    it("treats empty strings as missing", () => {
        expect(parseLinkResultQuery({ status: "", channel: "" })).toEqual({
            status: null,
            reason: null,
            channel: null,
            listener: null,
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

describe("isListenerResult", () => {
    it("is true only when listener is 1", () => {
        expect(isListenerResult(parseLinkResultQuery({ listener: "1" }))).toBe(
            true,
        );
        expect(isListenerResult(parseLinkResultQuery({ listener: "0" }))).toBe(
            false,
        );
        expect(isListenerResult(parseLinkResultQuery({}))).toBe(false);
    });

    it("does not treat listener results as channel links", () => {
        const query = parseLinkResultQuery({ status: "ok", listener: "1" });
        expect(isLinkSuccess(query.status)).toBe(true);
        expect(query.channel).toBeNull();
        expect(isListenerResult(query)).toBe(true);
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

    it("maps no_refresh_token to a consent hint", () => {
        expect(linkResultMessage("no_refresh_token")).toContain(
            "refresh token",
        );
    });

    it("maps link_failed to a generic failure hint", () => {
        expect(linkResultMessage("link_failed")).toContain("連結時發生錯誤");
    });

    it("maps cooldown to the two-hour limit hint", () => {
        expect(linkResultMessage("cooldown")).toContain("2 小時內只能綁定一次");
        expect(linkResultMessage("cooldown")).toContain("請稍後再試");
    });

    it("falls back to a generic message for unknown or missing reasons", () => {
        expect(linkResultMessage("something_else")).toContain("連結失敗");
        expect(linkResultMessage(null)).toContain("連結失敗");
    });
});
