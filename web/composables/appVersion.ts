/** `<meta>` name injected by the Vite app-version plugin. */
export const APP_VERSION_META = "app-version";

/** Returned when the page was not built with the app-version plugin. */
export const UNKNOWN_APP_VERSION = "unknown";

/**
 * Read the frontend build identifier from `<head>`.
 *
 * The Vite plugin writes `<package version>-<YYYYMMDD>+<UNIX build timestamp>`
 * into the `app-version` meta tag at build (and dev-server) time.
 */
export function readAppVersion(): string {
    if (typeof document === "undefined") return UNKNOWN_APP_VERSION;

    const meta = document.querySelector<HTMLMetaElement>(
        `meta[name="${APP_VERSION_META}"]`,
    );
    return meta?.content || UNKNOWN_APP_VERSION;
}
