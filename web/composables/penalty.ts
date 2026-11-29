import { BASE_URL } from "@/composables/utils";
import penaltyStatus from "@assets/data/penalty_status.json";
import api from "@composables/axios";

/** Rows per request. The list loads every page in the background. */
export const PENALTY_PAGE_SIZE = 500;

export interface PenItem {
    id: number;
    date: string;
    name: string;
    detail: string;
    state: number;
    history: [number, string][];
}

export function statusOf(status: string): (typeof penaltyStatus)[0] {
    return penaltyStatus.filter((x) => x.name == status)[0];
}

export function stateString(state: number): string {
    const statuses = ["未生效", "未完成", "進行中", "勉強過", "已完成"];
    return statuses[state] || "未知";
}

export function stateColor(state: number, mode: "bg" | "text" | "raw"): string {
    const colors = {
        bg: ["bg-5a716e", "bg-b91c1c", "bg-b45309", "bg-047857", "bg-4d7c0f"],
        text: [
            "text-7a938f",
            "text-f87171",
            "text-f59e0b",
            "text-10b981",
            "text-84cc16",
        ],
        raw: ["#7a938f", "#f87171", "#f59e0b", "#10b981", "#84cc16"],
    };
    return colors[mode][state] || colors[mode][0];
}

// ✅ 純函數，專門用來替換 HTML 中的圖片相對路徑，並補上延遲載入屬性
export function formatDetailHtml(detailContent?: string): string {
    if (!detailContent) return "";
    const base = BASE_URL.replace(/\/$/, "");
    return detailContent.replace(
        /<img\b((?:[^>"']|"[^"]*"|'[^']*')*)>/gi,
        (_match, raw: string) => {
            const selfClosing = /\/\s*$/.test(raw);
            let attributes = selfClosing ? raw.replace(/\/\s*$/, "") : raw;

            attributes = attributes.replace(
                /src=(['"])(\/api\/image\/[^'"]+)\1/,
                (_src, quote, path) => `src=${quote}${base}${path}${quote}`,
            );
            // Require an attribute boundary so `data-loading=` / `data-decoding=`
            // are not mistaken for the real attributes.
            if (!/(^|\s)loading\s*=/i.test(attributes)) {
                attributes = `${attributes.trimEnd()} loading="lazy"`;
            }
            if (!/(^|\s)decoding\s*=/i.test(attributes)) {
                attributes = `${attributes.trimEnd()} decoding="async"`;
            }

            return `<img${attributes}${selfClosing ? " /" : ""}>`;
        },
    );
}

export interface PenaltyPage {
    items: PenItem[];
    total: number | null;
}

/** Fetch one page of the archive. */
export async function fetchPenaltyPage(
    offset = 0,
    limit = PENALTY_PAGE_SIZE,
): Promise<PenaltyPage> {
    const response = await api.get<PenItem[]>("/api/penalty/list", {
        params: { limit, offset },
    });

    const items = response.data;
    const totalHeader = response.headers?.["x-total-count"];
    const total = totalHeader == null ? null : Number(totalHeader);

    return { items, total };
}

/** Fetch a single penalty, including its full detail and history. */
export async function fetchPenaltyDetail(id: number): Promise<PenItem> {
    const response = await api.get<PenItem>(`/api/penalty/detail/${id}`);
    return response.data;
}

/**
 * Load the whole archive in pages so the response size stays bounded as the
 * penalty table grows. `onPage` runs after every page, letting the caller
 * render the first page while the rest keeps loading.
 */
export async function loadAllPenalties(
    onPage: (items: PenItem[]) => void,
    limit = PENALTY_PAGE_SIZE,
): Promise<PenItem[]> {
    let page = await fetchPenaltyPage(0, limit);
    const items = [...page.items];
    onPage(page.items);

    while (
        page.total === null
            ? page.items.length === limit
            : items.length < page.total
    ) {
        page = await fetchPenaltyPage(items.length, limit);
        if (page.items.length === 0) break;
        items.push(...page.items);
        onPage(page.items);
    }

    return items;
}
