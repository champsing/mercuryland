/** Why a login verification (`POST /v1/auth/tick`) failed. */
export type AuthErrorKind = "invalid" | "transient";

/**
 * Classify a failed login verification so the OAuth callback page can decide
 * between telling the user to log in again and offering a retry.
 *
 * An HTTP response with a 4xx status means the backend looked at the token
 * and rejected it — retrying the same token cannot succeed (`"invalid"`).
 * Anything else is treated as `"transient"`: no response (network error or
 * timeout), a 5xx from the server, or a value that is not an error object at
 * all.
 */
export function classifyAuthError(error: unknown): AuthErrorKind {
    const status = responseStatus(error);
    if (status === null) return "transient";
    return status >= 400 && status < 500 ? "invalid" : "transient";
}

/** Duck-type the axios error shape (`error.response.status`) without
 *  importing axios, and return `null` for anything that does not carry a
 *  numeric status. */
function responseStatus(error: unknown): number | null {
    if (typeof error !== "object" || error === null) return null;

    const response = (error as { response?: unknown }).response;
    if (typeof response !== "object" || response === null) return null;

    const status = (response as { status?: unknown }).status;
    return typeof status === "number" ? status : null;
}
