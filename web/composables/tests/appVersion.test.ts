import { beforeEach, describe, expect, it } from "vitest";
import {
    APP_VERSION_META,
    UNKNOWN_APP_VERSION,
    readAppVersion,
} from "../appVersion";

describe("readAppVersion", () => {
    beforeEach(() => {
        document.head.innerHTML = "";
    });

    it("reads the meta tag injected at build time", () => {
        const meta = document.createElement("meta");
        meta.name = APP_VERSION_META;
        meta.content = "2.25.1-20261201+1796083200";
        document.head.appendChild(meta);

        expect(readAppVersion()).toBe("2.25.1-20261201+1796083200");
    });

    it("falls back when the meta tag is missing", () => {
        expect(readAppVersion()).toBe(UNKNOWN_APP_VERSION);
    });
});
