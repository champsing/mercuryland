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
