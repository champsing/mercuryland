/**
 * Extract the JWT from a Discord OAuth callback hash fragment, e.g.
 * `#token=eyJ...`. Returns `null` when the hash is missing or empty.
 */
export function parseTokenFromHash(hash: string): string | null {
    if (!hash) return null;

    const raw =
        hash.startsWith("#") || hash.startsWith("?") ? hash.slice(1) : hash;
    if (!raw) return null;

    const token = new URLSearchParams(raw).get("token")?.trim();
    return token ? token : null;
}
