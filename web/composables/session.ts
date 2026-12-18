import { resetAuthState, useAuthState } from "./authState";

const TOKEN_STORAGE_KEY = "token";

/** The display information decoded from the login JWT payload. */
export type SessionClaims = {
    discordId: string;
    admin: boolean;
    username: string;
    /** Resolved avatar CDN URL (never empty — falls back to the default). */
    avatarUrl: string;
    youtube: { id: string; name: string } | null;
};

/**
 * Build the Discord avatar CDN URL from the user id and avatar hash.
 *
 * Without a custom hash, Discord serves a default avatar picked by the
 * snowflake id (`(id >> 22) % 6`); the shift needs `BigInt` because ids
 * exceed the safe integer range.
 */
export function discordAvatarUrl(
    discordId: string,
    avatarHash: string | null | undefined,
): string {
    if (avatarHash) {
        return `https://cdn.discordapp.com/avatars/${discordId}/${avatarHash}.png?size=128`;
    }
    const index = (BigInt(discordId) >> BigInt(22)) % BigInt(6);
    return `https://cdn.discordapp.com/embed/avatars/${index}.png`;
}

/** Decode a base64url JWT segment into text (`null` when it is not valid). */
function decodeBase64UrlSegment(segment: string): string | null {
    const base64 = segment.replace(/-/g, "+").replace(/_/g, "/");
    const padded = base64 + "=".repeat((4 - (base64.length % 4)) % 4);
    try {
        const bytes = Uint8Array.from(atob(padded), (char) =>
            char.charCodeAt(0),
        );
        return new TextDecoder().decode(bytes);
    } catch {
        return null;
    }
}

/**
 * Decode the login JWT payload into the display session info.
 *
 * `discord_id` is a `u64` JSON number that can exceed
 * `Number.MAX_SAFE_INTEGER`, so its raw digits are taken from the payload
 * string instead of trusting `JSON.parse` with it. Returns `null` for tokens
 * that are not a three-segment JWT with a decodable payload.
 */
export function decodeSession(token: string): SessionClaims | null {
    const segments = token.split(".");
    if (segments.length !== 3) return null;

    const payload = decodeBase64UrlSegment(segments[1]);
    if (payload === null) return null;

    const idMatch = /"discord_id"\s*:\s*(\d+)/.exec(payload);
    if (!idMatch) return null;
    const discordId = idMatch[1];

    let claims: Record<string, unknown>;
    try {
        claims = JSON.parse(payload) as Record<string, unknown>;
    } catch {
        return null;
    }

    const youtube =
        claims.youtube !== null && typeof claims.youtube === "object"
            ? (claims.youtube as Record<string, unknown>)
            : null;
    const avatarHash =
        typeof claims.avatar === "string" && claims.avatar.length > 0
            ? claims.avatar
            : null;

    return {
        discordId,
        admin: claims.admin === true,
        username: typeof claims.username === "string" ? claims.username : "",
        avatarUrl: discordAvatarUrl(discordId, avatarHash),
        youtube:
            youtube &&
            typeof youtube.id === "string" &&
            typeof youtube.name === "string"
                ? { id: youtube.id, name: youtube.name }
                : null,
    };
}

/** Store the token and update the auth state from its claims. Call this
 *  whenever the backend hands back a token (login, callback, tick) instead of
 *  writing `localStorage` and the auth state separately. */
export function applyToken(token: string): void {
    localStorage.setItem(TOKEN_STORAGE_KEY, token);

    const authState = useAuthState();
    const session = decodeSession(token);
    authState.isAuthenticated = true;
    authState.isResolved = true;
    authState.admin = session?.admin ?? false;
    authState.username = session?.username ?? "";
    authState.avatarUrl = session?.avatarUrl ?? null;
    authState.youtube = session?.youtube ?? null;
}

/** Drop the token and reset the auth state to the logged-out defaults. */
export function clearSession(): void {
    localStorage.removeItem(TOKEN_STORAGE_KEY);
    resetAuthState();
}
