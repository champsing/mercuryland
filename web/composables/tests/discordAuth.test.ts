import { describe, expect, it } from "vitest";
import { parseTokenFromHash } from "../discordAuth";

describe("parseTokenFromHash", () => {
    it("extracts the token from a #token= fragment", () => {
        expect(parseTokenFromHash("#token=abc.def.ghi")).toBe("abc.def.ghi");
    });

    it("extracts the token when other parameters are present", () => {
        expect(parseTokenFromHash("#foo=1&token=abc.def&bar=2")).toBe(
            "abc.def",
        );
    });

    it("returns null for an empty or missing hash", () => {
        expect(parseTokenFromHash("")).toBeNull();
        expect(parseTokenFromHash("#")).toBeNull();
    });

    it("returns null when no token parameter exists", () => {
        expect(parseTokenFromHash("#foo=bar")).toBeNull();
    });

    it("returns null when the token is empty", () => {
        expect(parseTokenFromHash("#token=")).toBeNull();
        expect(parseTokenFromHash("#token=%20%20")).toBeNull();
    });

    it("accepts a hash without the leading marker", () => {
        expect(parseTokenFromHash("token=abc")).toBe("abc");
    });
});
