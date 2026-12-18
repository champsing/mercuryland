import { beforeEach, afterEach, describe, expect, it, vi } from "vitest";
import { useAuthState } from "../authState";
import {
    applyToken,
    clearSession,
    decodeSession,
    discordAvatarUrl,
} from "../session";

/** In-memory `localStorage` stand-in: the jsdom environment on Node 26 does
 *  not expose a real one (see the known storage.test failures). */
class MemoryStorage {
    private entries = new Map<string, string>();

    getItem(key: string): string | null {
        return this.entries.get(key) ?? null;
    }

    setItem(key: string, value: string): void {
        this.entries.set(key, value);
    }

    removeItem(key: string): void {
        this.entries.delete(key);
    }

    clear(): void {
        this.entries.clear();
    }
}

function encodeSegment(json: string): string {
    const bytes = new TextEncoder().encode(json);
    let binary = "";
    bytes.forEach((byte) => {
        binary += String.fromCharCode(byte);
    });
    return btoa(binary)
        .replace(/\+/g, "-")
        .replace(/\//g, "_")
        .replace(/=+$/, "");
}

/** Build a JWT-shaped token from a raw payload JSON string (no signature
 *  verification happens client-side, so any third segment works). */
function makeTokenFromJson(payloadJson: string): string {
    const header = encodeSegment(JSON.stringify({ alg: "HS256", typ: "JWT" }));
    return `${header}.${encodeSegment(payloadJson)}.test-signature`;
}

function makeToken(payload: object): string {
    return makeTokenFromJson(JSON.stringify(payload));
}

describe("decodeSession", () => {
    it("extracts the display claims from a token payload", () => {
        const token = makeToken({
            iat: 1000,
            exp: 2000,
            discord_id: 20971520,
            admin: true,
            username: "惡靈Oreki",
            avatar: "a_hash",
            youtube: { id: "UC123", name: "水星頻道" },
        });

        const session = decodeSession(token);

        expect(session).not.toBeNull();
        expect(session?.discordId).toBe("20971520");
        expect(session?.admin).toBe(true);
        // Non-ASCII names survive the base64url round trip via TextDecoder.
        expect(session?.username).toBe("惡靈Oreki");
        expect(session?.avatarUrl).toBe(
            "https://cdn.discordapp.com/avatars/20971520/a_hash.png?size=128",
        );
        expect(session?.youtube).toEqual({ id: "UC123", name: "水星頻道" });
    });

    it("keeps discord ids beyond the safe integer range exactly", () => {
        const token = makeTokenFromJson(
            '{"iat":1,"exp":2,"discord_id":9876543210123456789}',
        );

        expect(decodeSession(token)?.discordId).toBe("9876543210123456789");
    });

    it("falls back to the default avatar for legacy payloads", () => {
        const token = makeToken({ iat: 1, exp: 2, discord_id: 20971520 });

        const session = decodeSession(token);

        expect(session).not.toBeNull();
        expect(session?.admin).toBe(false);
        expect(session?.username).toBe("");
        // (20971520 >> 22) % 6 === 5
        expect(session?.avatarUrl).toBe(
            "https://cdn.discordapp.com/embed/avatars/5.png",
        );
        expect(session?.youtube).toBeNull();
    });

    it("treats an empty avatar hash like a missing one", () => {
        const token = makeTokenFromJson(
            '{"iat":1,"exp":2,"discord_id":1,"avatar":""}',
        );

        expect(decodeSession(token)?.avatarUrl).toBe(
            "https://cdn.discordapp.com/embed/avatars/0.png",
        );
    });

    it("ignores a malformed youtube claim", () => {
        const token = makeTokenFromJson(
            '{"iat":1,"exp":2,"discord_id":1,"youtube":{"id":123}}',
        );

        expect(decodeSession(token)?.youtube).toBeNull();
    });

    it("returns null for malformed tokens", () => {
        expect(decodeSession("")).toBeNull();
        expect(decodeSession("not-a-token")).toBeNull();
        expect(decodeSession("header.payload")).toBeNull();
        expect(decodeSession("header.!!!.signature")).toBeNull();
        expect(decodeSession("header.not-base64!.signature")).toBeNull();
        expect(
            decodeSession(`header.${encodeSegment("not json")}.signature`),
        ).toBeNull();
        expect(decodeSession(makeToken({ iat: 1, exp: 2 }))).toBeNull();
    });
});

describe("discordAvatarUrl", () => {
    it("builds the CDN url for a custom avatar hash", () => {
        expect(discordAvatarUrl("20971520", "a_hash")).toBe(
            "https://cdn.discordapp.com/avatars/20971520/a_hash.png?size=128",
        );
    });

    it("picks the default avatar bucket from the snowflake id", () => {
        expect(discordAvatarUrl("20971520", null)).toBe(
            "https://cdn.discordapp.com/embed/avatars/5.png",
        );
        expect(discordAvatarUrl("20971520", "")).toBe(
            "https://cdn.discordapp.com/embed/avatars/5.png",
        );
        expect(discordAvatarUrl("0", undefined)).toBe(
            "https://cdn.discordapp.com/embed/avatars/0.png",
        );
    });
});

describe("applyToken / clearSession", () => {
    beforeEach(() => {
        vi.stubGlobal("localStorage", new MemoryStorage());
        clearSession();
    });

    afterEach(() => {
        vi.unstubAllGlobals();
    });

    it("stores the token and fills the auth state", () => {
        const token = makeToken({
            iat: 1,
            exp: 2,
            discord_id: 20971520,
            admin: true,
            username: "惡靈Oreki",
            avatar: "a_hash",
            youtube: { id: "UC1", name: "水星頻道" },
        });

        applyToken(token);

        const state = useAuthState();
        expect(localStorage.getItem("token")).toBe(token);
        expect(state.isAuthenticated).toBe(true);
        expect(state.isResolved).toBe(true);
        expect(state.admin).toBe(true);
        expect(state.username).toBe("惡靈Oreki");
        expect(state.avatarUrl).toBe(
            "https://cdn.discordapp.com/avatars/20971520/a_hash.png?size=128",
        );
        expect(state.youtube).toEqual({ id: "UC1", name: "水星頻道" });
    });

    it("keeps the session logged in when the token cannot be decoded", () => {
        applyToken("garbage");

        const state = useAuthState();
        expect(localStorage.getItem("token")).toBe("garbage");
        expect(state.isAuthenticated).toBe(true);
        expect(state.admin).toBe(false);
        expect(state.username).toBe("");
        expect(state.avatarUrl).toBeNull();
        expect(state.youtube).toBeNull();
    });

    it("drops the token and resets the auth state", () => {
        applyToken(
            makeToken({
                iat: 1,
                exp: 2,
                discord_id: 20971520,
                admin: true,
                username: "惡靈Oreki",
            }),
        );

        clearSession();

        const state = useAuthState();
        expect(localStorage.getItem("token")).toBeNull();
        expect(state.isAuthenticated).toBe(false);
        expect(state.isResolved).toBe(true);
        expect(state.admin).toBe(false);
        expect(state.username).toBe("");
        expect(state.avatarUrl).toBeNull();
        expect(state.youtube).toBeNull();
    });
});
