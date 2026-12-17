import api from "@composables/axios";
import { formatDate } from "@composables/utils";

/** Rows per request. The viewer loads further pages on demand. */
export const AUDIT_PAGE_SIZE = 100;

export interface AuditActor {
    kind: string;
    id: string;
}

export interface AuditTarget {
    table?: string | null;
    id?: string | null;
}

export interface AuditRecord {
    schema: number;
    time: string;
    category: string;
    actor: AuditActor;
    action: string;
    target?: AuditTarget | null;
    before?: unknown;
    after?: unknown;
    amount?: number | null;
    balance?: number | null;
    source?: string | null;
    extra?: unknown;
}

export interface AuditQuery {
    /** Inclusive start of the date range (`YYYY-MM-DD`). */
    from: string;
    /** Inclusive end of the date range (`YYYY-MM-DD`). */
    to: string;
    category?: string;
    actor?: string;
    action?: string;
    limit?: number;
    offset?: number;
}

/** A `VaDateInput` range model; either end may be empty. */
export interface AuditDateRange {
    start?: Date | null;
    end?: Date | null;
}

/**
 * Normalize a date-range selection into inclusive `from`/`to` strings.
 *
 * A one-ended selection becomes a single day, a reversed selection is swapped,
 * and an empty or invalid selection falls back to `today`.
 */
export function auditRangeQuery(
    range: AuditDateRange | null | undefined,
    today: Date = new Date(),
): { from: string; to: string } {
    const selected = [range?.start, range?.end].filter(
        (date): date is Date =>
            date instanceof Date && !Number.isNaN(date.getTime()),
    );
    if (!selected.length) {
        return { from: formatDate(today), to: formatDate(today) };
    }

    const [earlier, later] = [selected[0], selected[selected.length - 1]].sort(
        (a, b) => a.getTime() - b.getTime(),
    );
    return { from: formatDate(earlier), to: formatDate(later) };
}

export interface AuditPage {
    items: AuditRecord[];
    total: number;
}

/** Fetch one page of audit records for the given filters. */
export async function fetchAuditPage(query: AuditQuery): Promise<AuditPage> {
    const response = await api.get<AuditRecord[]>("/v1/audit/list", {
        params: query,
    });

    const items = response.data;
    const totalHeader = response.headers?.["x-total-count"];
    const offset = query.offset ?? 0;
    // The API reports the full row count in `X-Total-Count`; when a proxy
    // strips it, fall back to the rows seen so far so paging still works.
    const total =
        totalHeader == null ? offset + items.length : Number(totalHeader);

    return { items, total };
}

export type ActorPlatform = "discord" | "youtube";

export interface ActorProfile {
    platform: ActorPlatform;
    id: string;
    handle: string;
    avatarUrl: string;
}

interface ActorProfileResponse {
    platform: string;
    /** Serialized as a string because Discord IDs exceed JS's safe integers. */
    id: string;
    handle: string;
    avatar_url: string;
}

/**
 * Display label for an audit actor.
 *
 * System actors read as `系統：<id>` so new system services need no id → name
 * mapping; everything else keeps the raw `kind:id` (or bare `kind`) form.
 */
export function actorLabel(kind: string, id: string): string {
    if (kind === "system") return id ? `系統：${id}` : "系統";
    return id ? `${kind}:${id}` : kind;
}

/**
 * Resolve Discord and YouTube actor IDs to names and avatar URLs.
 *
 * Returns a map keyed by `platform:id`. Invalid or blank IDs are skipped; the
 * caller keeps using its fallback label for those.
 */
export async function fetchActorProfiles(
    discordIds: string[],
    youtubeIds: string[],
): Promise<Record<string, ActorProfile>> {
    const uniqueDiscord = [...new Set(discordIds)].filter((id) =>
        /^\d+$/.test(id),
    );
    const uniqueYoutube = [...new Set(youtubeIds)].filter(
        (id) => id && !/^\d+$/.test(id),
    );
    if (!uniqueDiscord.length && !uniqueYoutube.length) return {};

    const response = await api.get<ActorProfileResponse[]>("/v1/audit/actors", {
        params: {
            ids: uniqueDiscord.join(","),
            youtube: uniqueYoutube.join(","),
        },
    });

    const profiles: Record<string, ActorProfile> = {};
    for (const item of response.data ?? []) {
        const platform: ActorPlatform =
            item.platform === "youtube" ? "youtube" : "discord";
        const id = String(item.id);
        profiles[`${platform}:${id}`] = {
            platform,
            id,
            handle: item.handle,
            avatarUrl: item.avatar_url,
        };
    }
    return profiles;
}
