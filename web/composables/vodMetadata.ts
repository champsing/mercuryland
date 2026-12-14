import { ref, type Ref } from "vue";
import { isAxiosError } from "axios";
import api from "./axios";
import { formatHMS, parseHMS } from "./vod";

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

/** Shown when the admin presses the robot button with an empty code field. */
export const EMPTY_LINK_MESSAGE = "請先輸入 YouTube 連結代碼";
/** Shown when the scrape fails or the code does not resolve to a video. */
export const METADATA_FAILED_MESSAGE =
    "無法獲取影片資訊，請檢查連結代碼是否正確";
/** Shown when a save collides with the unique index on `video.link`. */
export const DUPLICATE_LINK_MESSAGE = "此影片代碼已被其他直播紀錄使用";

/** The status `/api/video/{insert,update}` answers on a duplicate code. */
const HTTP_CONFLICT = 409;
/** The backend's scrape has no timeout of its own, so the client owns one. */
const METADATA_TIMEOUT_MS = 15_000;
/** How long the success line stays up after a refetch. */
const SUCCESS_VISIBLE_MS = 3_000;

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

    const seconds = parseHMS(duration);
    return Number.isFinite(seconds) ? seconds : null;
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

/** Parses a stored `H:MM:SS` duration straight into a `VaTimeInput` value. */
export function durationToTimeDate(raw?: string | null): Date | null {
    const seconds = parseMetadataDuration(raw);
    return seconds == null ? null : secondsToTimeDate(seconds);
}

/** Formats a `VaTimeInput` value as the `HH:MM:SS` string the API stores. */
export function timeDateToHMS(value: Date): string {
    return formatHMS(
        value.getHours() * 3600 + value.getMinutes() * 60 + value.getSeconds(),
    );
}

/**
 * Maps a failed save onto the message the dialogs show.
 *
 * Both `/api/video/insert` and `/api/video/update` answer 409 when the code
 * already belongs to another video, so the mapping lives here instead of being
 * repeated — and forgotten — per form.
 */
export function describeVodSaveError(error: unknown, fallback: string): string {
    if (isAxiosError(error) && error.response?.status === HTTP_CONFLICT) {
        return DUPLICATE_LINK_MESSAGE;
    }
    return fallback;
}

/** The fields a metadata refetch overwrites. */
export interface VodMetadataTarget {
    link: string;
    title: string;
    date: Date | null;
}

/**
 * Applies fetched metadata onto a form.
 *
 * The code always comes from the response, so a pasted URL collapses to the
 * bare code that was actually fetched; title and date only overwrite when
 * YouTube reported them.
 */
export function applyVodMetadata(
    metadata: VodMetadata,
    target: VodMetadataTarget,
): void {
    target.link = metadata.link;

    if (metadata.title) {
        target.title = metadata.title;
    }

    const uploadDate = metadata.date ? new Date(metadata.date) : null;
    if (uploadDate && !Number.isNaN(uploadDate.getTime())) {
        target.date = uploadDate;
    }
}

export interface VodMetadataAutofillOptions {
    /** Form the metadata is written into. */
    form: VodMetadataTarget;
    /** `VaTimeInput` model for the stream length. */
    duration: Ref<Date | null>;
    /** The dialog's shared error line. */
    error: Ref<string | null>;
    /** The dialog's shared success line. */
    success: Ref<string | null>;
    /** Dialog-specific success copy, e.g. 「新增」 vs 「重新獲取」. */
    successMessage: string;
    /** Override for the scrape budget (tests). */
    timeoutMs?: number;
}

export interface VodMetadataAutofill {
    isFetching: Ref<boolean>;
    refetch: () => Promise<void>;
    /** Aborts an in-flight refetch; call when the dialog closes or reopens. */
    cancel: () => void;
}

/**
 * Wires a VOD dialog's robot button to `/api/video/metadata`.
 *
 * Owns everything both dialogs used to duplicate: the blank-code guard, the
 * in-flight flag, the abort/timeout of a superseded scrape, the mapping onto
 * the form, and the success/error copy. The dialog keeps its own form object
 * and its own success wording, nothing else.
 */
export function useVodMetadataAutofill(
    options: VodMetadataAutofillOptions,
): VodMetadataAutofill {
    const { form, duration, error, success, successMessage } = options;
    const timeoutMs = options.timeoutMs ?? METADATA_TIMEOUT_MS;

    const isFetching = ref(false);
    let controller: AbortController | null = null;
    let successTimer: ReturnType<typeof setTimeout> | null = null;

    const clearSuccessTimer = () => {
        if (successTimer !== null) {
            clearTimeout(successTimer);
            successTimer = null;
        }
    };

    const cancel = () => {
        controller?.abort();
        controller = null;
        clearSuccessTimer();
        isFetching.value = false;
    };

    const refetch = async () => {
        // `VaButton`'s loading state does not block clicks, so guard re-entry
        // here or one impatient double-click buys two server-side scrapes.
        if (isFetching.value) return;

        if (!normalizeVideoLink(form.link)) {
            error.value = EMPTY_LINK_MESSAGE;
            return;
        }

        controller?.abort();
        clearSuccessTimer();

        const current = new AbortController();
        controller = current;
        isFetching.value = true;
        error.value = null;

        try {
            const metadata = await fetchVodMetadata(form.link, {
                signal: current.signal,
                timeoutMs,
            });

            // The dialog may have been closed, reopened on another VOD, or the
            // button pressed again while this was in flight.
            if (current.signal.aborted) return;

            applyVodMetadata(metadata, form);
            if (metadata.durationSeconds != null) {
                duration.value = secondsToTimeDate(metadata.durationSeconds);
            }

            success.value = successMessage;
            successTimer = setTimeout(() => {
                success.value = null;
                successTimer = null;
            }, SUCCESS_VISIBLE_MS);
        } catch (caught) {
            if (current.signal.aborted) return;
            console.error("Failed to fetch video metadata", caught);
            error.value = METADATA_FAILED_MESSAGE;
        } finally {
            if (controller === current) {
                controller = null;
                isFetching.value = false;
            }
        }
    };

    return { isFetching, refetch, cancel };
}

/**
 * Asks the backend to scrape YouTube's microdata for a video code.
 *
 * The backend only understands a bare code, so the input is normalized first;
 * the normalized code is returned with the metadata so callers can store
 * exactly what was fetched.
 */
export async function fetchVodMetadata(
    input: string,
    options: { signal?: AbortSignal; timeoutMs?: number } = {},
): Promise<VodMetadata> {
    const link = normalizeVideoLink(input);
    if (!link) {
        throw new Error(EMPTY_LINK_MESSAGE);
    }

    const response = await api.post<MetadataResponse>(
        "/api/video/metadata",
        { url: link },
        { signal: options.signal, timeout: options.timeoutMs },
    );
    const metadata = response.data ?? {};

    return {
        link,
        title: metadata.title?.trim() || null,
        date: metadata.date ?? null,
        durationSeconds: parseMetadataDuration(metadata.duration),
    };
}
