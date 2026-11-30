import api from "@composables/axios";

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
    date: string;
    category?: string;
    actor?: string;
    action?: string;
    limit?: number;
    offset?: number;
}

export interface AuditPage {
    items: AuditRecord[];
    total: number;
}

/** Fetch one page of audit records for the given filters. */
export async function fetchAuditPage(query: AuditQuery): Promise<AuditPage> {
    const response = await api.get<AuditRecord[]>("/api/audit/list", {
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

    const response = await api.get<ActorProfileResponse[]>(
        "/api/audit/actors",
        {
            params: {
                ids: uniqueDiscord.join(","),
                youtube: uniqueYoutube.join(","),
            },
        },
    );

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
