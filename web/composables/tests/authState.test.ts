import { describe, expect, it } from "vitest";
import { resetAuthState, useAuthState } from "../authState";

describe("useAuthState", () => {
    it("returns the same reactive singleton on every call", () => {
        const a = useAuthState();
        const b = useAuthState();

        expect(a).toBe(b);
    });

    it("starts unauthenticated with empty display fields", () => {
        const state = useAuthState();
        expect(state.isAuthenticated).toBe(false);
        expect(state.isResolved).toBe(false);
        expect(state.admin).toBe(false);
        expect(state.username).toBe("");
        expect(state.avatarUrl).toBeNull();
        expect(state.youtube).toBeNull();
    });

    it("resetAuthState clears every session field", () => {
        const state = useAuthState();
        state.isAuthenticated = true;
        state.admin = true;
        state.username = "惡靈Oreki";
        state.avatarUrl = "https://cdn.discordapp.com/avatars/1/a.png";
        state.youtube = { id: "UC1", name: "水星頻道" };

        resetAuthState();

        expect(state.isAuthenticated).toBe(false);
        expect(state.isResolved).toBe(true);
        expect(state.admin).toBe(false);
        expect(state.username).toBe("");
        expect(state.avatarUrl).toBeNull();
        expect(state.youtube).toBeNull();
    });

    it("shares mutations across callers", () => {
        const a = useAuthState();
        a.isAuthenticated = true;
        a.isResolved = true;
        a.admin = true;
        a.username = "惡靈Oreki";
        a.avatarUrl = "https://cdn.discordapp.com/avatars/1/a.png";
        a.youtube = { id: "UC1", name: "水星頻道" };

        const b = useAuthState();
        expect(b.isAuthenticated).toBe(true);
        expect(b.isResolved).toBe(true);
        expect(b.admin).toBe(true);
        expect(b.username).toBe("惡靈Oreki");
        expect(b.avatarUrl).toBe("https://cdn.discordapp.com/avatars/1/a.png");
        expect(b.youtube).toEqual({ id: "UC1", name: "水星頻道" });

        // Reset so this test does not leak state into others.
        resetAuthState();
        expect(useAuthState().isAuthenticated).toBe(false);
    });
});
