import api from "./axios";

/** The subset of YouTube metadata the VOD editor auto-fills. */
export interface VodMetadata {
    /** Bare video code, normalized from whatever the admin typed. */
    link: string;
    title: string | null;
    /** Upload date as reported by YouTube (ISO 8601), when available. */
    date: string | null;
    /** Stream length in seconds, when YouTube reports a parseable duration. */
    durationSeconds: number | null;
}

interface MetadataResponse {
    title?: string | null;
    date?: string | null;
    duration?: string | null;
}

const BARE_CODE = /^[A-Za-z0-9_-]{6,}$/;

/**
 * Reduces whatever an admin pastes into a bare YouTube video code.
 *
 * Accepts a bare code, `watch?v=` URLs, `youtu.be` short links and
 * `/live/`, `/shorts/` or `/embed/` URLs. Anything else is returned trimmed, so
 * a wrong paste still reaches the API and produces a readable error instead of
 * being silently mangled.
 */
export function normalizeVideoLink(input: string): string {
    const value = input.trim();
    if (!value || BARE_CODE.test(value)) return value;

    const patterns = [
        /[?&]v=([A-Za-z0-9_-]{6,})/,
        /youtu\.be\/([A-Za-z0-9_-]{6,})/,
        /\/(?:live|shorts|embed)\/([A-Za-z0-9_-]{6,})/,
    ];

    for (const pattern of patterns) {
        const match = value.match(pattern);
        if (match) return match[1];
    }

    return value;
}

/**
 * Converts the duration string from `/api/video/metadata` (`M:SS` or `H:MM:SS`)
 * into seconds. Returns null for anything else, including the raw ISO-8601
 * values the endpoint passes through unchanged.
 */
export function parseMetadataDuration(duration?: string | null): number | null {
    if (!duration) return null;

    const parts = duration.split(":").map((part) => Number(part));
    if (parts.some((part) => !Number.isFinite(part))) return null;

    if (parts.length === 2) return parts[0] * 60 + parts[1];
    if (parts.length === 3) return parts[0] * 3600 + parts[1] * 60 + parts[2];

    return null;
}

/**
 * Wraps a duration in seconds into a Date anchored at local midnight, which is
 * the shape Vuestic's `VaTimeInput` expects for a time-of-day value.
 */
export function secondsToTimeDate(seconds: number): Date {
    const whole = Math.max(0, Math.round(seconds));
    const date = new Date();
    date.setHours(0, 0, 0, 0);
    date.setHours(
        Math.floor(whole / 3600),
        Math.floor((whole % 3600) / 60),
        whole % 60,
        0,
    );
    return date;
}

/**
 * Asks the backend to scrape YouTube's microdata for a video code.
 *
 * The backend only understands a bare code, so the input is normalized first;
 * the normalized code is returned with the metadata so callers can store
 * exactly what was fetched.
 */
export async function fetchVodMetadata(input: string): Promise<VodMetadata> {
    const link = normalizeVideoLink(input);
    if (!link) {
        throw new Error("請先輸入 YouTube 連結代碼");
    }

    const response = await api.post<MetadataResponse>("/api/video/metadata", {
        url: link,
    });
    const metadata = response.data ?? {};

    return {
        link,
        title: metadata.title?.trim() || null,
        date: metadata.date ?? null,
        durationSeconds: parseMetadataDuration(metadata.duration),
    };
}
