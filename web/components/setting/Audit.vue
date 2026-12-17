<script setup lang="ts">
import {
    actorLabel as actorLabelText,
    AUDIT_PAGE_SIZE,
    auditRangeQuery,
    fetchActorProfiles,
    fetchAuditPage,
    type ActorProfile,
    type AuditRecord,
} from "@/composables/audit";
import { useAuthState } from "@/composables/authState";
import { formatDate, parseDate } from "@/composables/utils";
import {
    BrandDiscord,
    BrandYoutube,
    Gavel,
    Settings,
    Terminal,
} from "@vicons/tabler";
import { computed, ref, watch, type Component } from "vue";
import { RouterLink } from "vue-router";
import { VaDateInput, VaIcon, VaInput, VaModal } from "vuestic-ui";

document.title = "稽核紀錄 - 水星人的夢幻樂園";

const authState = useAuthState();

/** Display label and dark-surface chip colours for each audit category. */
const categoryStyles: Record<string, { label: string; chip: string }> = {
    auth: {
        label: "認證",
        chip: "border-sky-400/30 bg-sky-400/15 text-sky-200",
    },
    penalty: {
        label: "懲罰",
        chip: "border-indigo-400/30 bg-indigo-400/15 text-indigo-200",
    },
    video: {
        label: "直播",
        chip: "border-emerald-400/30 bg-emerald-400/15 text-emerald-200",
    },
    image: {
        label: "圖片",
        chip: "border-cyan-400/30 bg-cyan-400/15 text-cyan-200",
    },
    setting: {
        label: "設定",
        chip: "border-amber-400/30 bg-amber-400/15 text-amber-200",
    },
    wheel: {
        label: "轉盤",
        chip: "border-fuchsia-400/30 bg-fuchsia-400/15 text-fuchsia-200",
    },
    coin: {
        label: "水星幣",
        chip: "border-yellow-400/30 bg-yellow-400/15 text-yellow-200",
    },
    user: {
        label: "使用者",
        chip: "border-violet-400/30 bg-violet-400/15 text-violet-200",
    },
    vote: {
        label: "投票",
        chip: "border-rose-400/30 bg-rose-400/15 text-rose-200",
    },
};

const categoryOptions = [
    { value: "", label: "全部" },
    ...Object.entries(categoryStyles).map(([value, meta]) => ({
        value,
        label: meta.label,
    })),
];

const chipBase =
    "inline-flex items-center whitespace-nowrap rounded-full border px-2 py-0.5 text-xs font-medium";

const selectedRange = ref<{ start: Date | null; end: Date | null }>({
    start: new Date(),
    end: new Date(),
});
const activeCategory = ref("");
const actorFilter = ref("");
const actionFilter = ref("");

const items = ref<AuditRecord[]>([]);
const total = ref(0);
const actorProfiles = ref<Record<string, ActorProfile>>({});
const pendingActorIds = new Set<string>();
const isLoading = ref(false);
const isLoadingMore = ref(false);
const hasLoaded = ref(false);
const loadError = ref("");
const selectedRecord = ref<AuditRecord | null>(null);
const detailOpen = ref(false);

const selectedProfile = computed(() =>
    selectedRecord.value ? actorProfile(selectedRecord.value) : null,
);

const selectedSource = computed(() =>
    selectedRecord.value ? actorSource(selectedRecord.value) : null,
);

// Cancels stale responses when filters change while a request is in flight.
let loadToken = 0;

const hasMore = computed(() => items.value.length < total.value);

const rows = computed(() =>
    items.value.map((record) => ({
        record,
        profile: actorProfile(record),
        source: actorSource(record),
    })),
);

function categoryLabel(category: string): string {
    return categoryStyles[category]?.label ?? category;
}

function categoryChipClass(category: string): string {
    return (
        categoryStyles[category]?.chip ??
        "border-white/10 bg-white/5 text-zinc-300"
    );
}

function targetLabel(record: AuditRecord): string {
    const table = record.target?.table ?? "";
    const id = record.target?.id ?? "";
    if (table && id) return `${table}#${id}`;
    if (id) return `#${id}`;
    return table;
}

function actorLabel(record: AuditRecord): string {
    return actorLabelText(record.actor.kind, record.actor.id);
}

interface ActorSource {
    icon: Component;
    class: string;
    label: string;
}

/** Source badges make the platform obvious at a glance. */
const ACTOR_SOURCES: Record<string, ActorSource> = {
    discord: {
        icon: BrandDiscord,
        class: "text-indigo-400",
        label: "Discord",
    },
    youtube: {
        icon: BrandYoutube,
        class: "text-red-400",
        label: "YouTube",
    },
    admin: {
        icon: Gavel,
        class: "text-amber-300",
        label: "管理員（設定檔授權）",
    },
    system: {
        icon: Settings,
        class: "text-zinc-300",
        label: "系統（程式本身）",
    },
};

/** Legend entries; new actor kinds appear here automatically. */
const actorSourceEntries = Object.entries(ACTOR_SOURCES);

function actorSource(record: AuditRecord): ActorSource | null {
    return ACTOR_SOURCES[record.actor.kind] ?? null;
}

function actorProfile(record: AuditRecord): ActorProfile | null {
    const platform = record.actor.kind === "youtube" ? "youtube" : "discord";
    return actorProfiles.value[`${platform}:${record.actor.id}`] ?? null;
}

/** YouTube channel names are not handles, so only Discord gets the @ prefix. */
function profileLabel(profile: ActorProfile): string {
    return profile.platform === "discord"
        ? `@${profile.handle}`
        : profile.handle;
}

/** Fetch platform profiles for actors not yet resolved. Cosmetic only: errors
 *  leave the raw kind:id label in place. */
async function loadActorProfiles() {
    const records = items.value;
    const discordIds = [
        ...new Set(
            records
                .filter(
                    (record) =>
                        record.actor.kind === "admin" ||
                        record.actor.kind === "discord",
                )
                .map((record) => record.actor.id)
                .filter(Boolean),
        ),
    ].filter(
        (id) =>
            !(`discord:${id}` in actorProfiles.value) &&
            !pendingActorIds.has(`discord:${id}`),
    );
    const youtubeIds = [
        ...new Set(
            records
                .filter((record) => record.actor.kind === "youtube")
                .map((record) => record.actor.id)
                .filter(Boolean),
        ),
    ].filter(
        (id) =>
            !(`youtube:${id}` in actorProfiles.value) &&
            !pendingActorIds.has(`youtube:${id}`),
    );
    if (!discordIds.length && !youtubeIds.length) return;

    const pendingKeys = [
        ...discordIds.map((id) => `discord:${id}`),
        ...youtubeIds.map((id) => `youtube:${id}`),
    ];
    pendingKeys.forEach((key) => pendingActorIds.add(key));
    try {
        const profiles = await fetchActorProfiles(discordIds, youtubeIds);
        actorProfiles.value = { ...actorProfiles.value, ...profiles };
    } catch {
        // Keep the fallback label; profiles are not essential to reading a log.
    } finally {
        pendingKeys.forEach((key) => pendingActorIds.delete(key));
    }
}

function formatTime(time: string): string {
    if (!time) return "—";
    const date = new Date(time);
    if (Number.isNaN(date.getTime())) return time;
    return date.toLocaleString("zh-TW", { hour12: false });
}

function prettyJson(value: unknown): string {
    if (value == null) return "";
    try {
        return JSON.stringify(value, null, 2);
    } catch {
        return String(value);
    }
}

function buildQuery(offset: number) {
    return {
        ...auditRangeQuery(selectedRange.value),
        category: activeCategory.value || undefined,
        actor: actorFilter.value.trim() || undefined,
        action: actionFilter.value.trim() || undefined,
        limit: AUDIT_PAGE_SIZE,
        offset,
    };
}

async function load(reset: boolean) {
    if (!authState.isAuthenticated) return;

    const token = ++loadToken;
    const offset = reset ? 0 : items.value.length;

    if (reset) {
        isLoading.value = true;
        items.value = [];
        total.value = 0;
    } else {
        isLoadingMore.value = true;
    }
    loadError.value = "";

    try {
        const page = await fetchAuditPage(buildQuery(offset));
        if (token !== loadToken) return;

        items.value = reset ? page.items : [...items.value, ...page.items];
        total.value = page.total;
        hasLoaded.value = true;
        void loadActorProfiles();
    } catch (error) {
        if (token !== loadToken) return;

        const status = (error as { response?: { status?: number } })?.response
            ?.status;
        loadError.value =
            status === 403
                ? "請先登入管理員帳號"
                : status === 400
                  ? "查詢日期區間無效，或超過 366 天上限。"
                  : "載入稽核紀錄失敗，請稍後再試。";
        hasLoaded.value = true;
    } finally {
        if (token === loadToken) {
            isLoading.value = false;
            isLoadingMore.value = false;
        }
    }
}

function applyFilters() {
    load(true);
}

function selectCategory(value: string) {
    if (activeCategory.value === value) return;
    activeCategory.value = value;
    load(true);
}

function loadMore() {
    if (isLoading.value || isLoadingMore.value || !hasMore.value) return;
    load(false);
}

function openDetail(record: AuditRecord) {
    selectedRecord.value = record;
    detailOpen.value = true;
}

// The token check finishes after the route mounts, so wait for the auth state
// to resolve before requesting. Logging out clears anything already loaded.
watch(
    () => [authState.isResolved, authState.isAuthenticated],
    ([resolved, authenticated]) => {
        if (!resolved) return;

        if (authenticated) {
            if (!hasLoaded.value && !isLoading.value) load(true);
            return;
        }

        loadToken++;
        items.value = [];
        total.value = 0;
        actorProfiles.value = {};
        pendingActorIds.clear();
        hasLoaded.value = false;
        loadError.value = "";
        detailOpen.value = false;
        selectedRecord.value = null;
    },
    { immediate: true },
);
</script>

<template>
    <main class="audit-page bg-page-surface">
        <section class="page-content">
            <header class="mb-4 flex flex-col gap-3">
                <RouterLink
                    to="/settings"
                    class="inline-flex w-fit items-center gap-1.5 rounded-full border border-white/10 bg-white/5 px-3 py-1.5 text-sm font-medium text-zinc-300 transition-colors hover:bg-white/10 hover:text-white focus:outline-none focus-visible:ring-2 focus-visible:ring-sky-300/60"
                >
                    <VaIcon name="arrow_back" size="small" aria-hidden="true" />
                    系統設定
                </RouterLink>
                <div class="min-w-0">
                    <h1 class="text-2xl font-bold text-neutral-100">
                        稽核紀錄
                    </h1>
                    <p class="mt-1 text-sm text-zinc-400">
                        管理員操作與系統寫入紀錄
                    </p>
                </div>
            </header>

            <div
                v-if="!authState.isResolved"
                class="py-2 text-sm text-zinc-400"
                role="status"
            >
                正在確認登入狀態…
            </div>
            <div
                v-else-if="!authState.isAuthenticated"
                class="rounded-2xl border border-zinc-700/60 bg-zinc-900/50 p-6 text-center"
                role="status"
            >
                <h2 class="text-lg font-semibold text-zinc-200">
                    需要管理員權限
                </h2>
                <p class="mt-2 text-sm text-zinc-400">
                    此頁面僅供管理員使用，請從左上角選單點選「開啟管理」並完成
                    Discord 驗證登入。
                </p>
            </div>

            <template v-else>
                <section
                    class="audit-filter-panel mb-3 rounded-3xl"
                    aria-label="稽核紀錄篩選"
                >
                    <div class="audit-filter-bar">
                        <VaDateInput
                            v-model="selectedRange"
                            :format-date="formatDate"
                            :parse-date="parseDate"
                            manual-input
                            mode="range"
                            aria-label="稽核日期區間"
                            class="audit-date min-w-0"
                        />
                        <VaInput
                            v-model="actorFilter"
                            aria-label="依 Actor 篩選"
                            placeholder="Actor（kind 或 id）"
                            class="min-w-0"
                            @keyup.enter="applyFilters"
                        >
                            <template #prependInner>
                                <VaIcon
                                    name="person_search"
                                    size="small"
                                    aria-hidden="true"
                                />
                            </template>
                        </VaInput>
                        <VaInput
                            v-model="actionFilter"
                            aria-label="依 Action 篩選"
                            placeholder="Action 關鍵字"
                            class="min-w-0"
                            @keyup.enter="applyFilters"
                        >
                            <template #prependInner>
                                <VaIcon
                                    name="manage_search"
                                    size="small"
                                    aria-hidden="true"
                                />
                            </template>
                        </VaInput>
                        <button
                            type="button"
                            class="inline-flex items-center justify-center gap-1.5 rounded-full border border-white/10 bg-[#5bc6a1] px-4 py-2 text-sm font-semibold text-zinc-900 transition-colors hover:bg-[#3db088] focus:outline-none focus-visible:ring-2 focus-visible:ring-sky-300/60"
                            @click="applyFilters"
                        >
                            <VaIcon
                                name="search"
                                size="small"
                                aria-hidden="true"
                            />
                            查詢
                        </button>
                    </div>

                    <div
                        class="flex gap-2 overflow-x-auto pb-1"
                        role="group"
                        aria-label="稽核類別"
                    >
                        <button
                            v-for="option in categoryOptions"
                            :key="option.value || 'all'"
                            type="button"
                            :aria-pressed="activeCategory === option.value"
                            class="shrink-0 rounded-full border px-3 py-1 text-sm font-medium transition-colors focus:outline-none focus-visible:ring-2 focus-visible:ring-sky-300/60"
                            :class="
                                activeCategory === option.value
                                    ? 'border-white/20 bg-white/15 text-white'
                                    : 'border-white/10 bg-white/5 text-zinc-300 hover:bg-white/10 hover:text-white'
                            "
                            @click="selectCategory(option.value)"
                        >
                            {{ option.label }}
                        </button>
                    </div>
                </section>

                <div
                    class="mb-3 flex flex-wrap items-center justify-between gap-2 px-1 text-sm text-zinc-400"
                >
                    <p>
                        共
                        <span
                            class="text-base font-bold leading-none text-zinc-100 tabular-nums"
                        >
                            {{ total }}
                        </span>
                        筆
                        <template v-if="hasLoaded">
                            ／ 已顯示
                            <span
                                class="font-semibold text-zinc-200 tabular-nums"
                            >
                                {{ items.length }}
                            </span>
                        </template>
                    </p>
                    <div
                        class="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs"
                        title="來源圖例"
                        aria-label="來源圖例"
                    >
                        <span
                            v-for="[kind, source] in actorSourceEntries"
                            :key="kind"
                            class="inline-flex items-center gap-1"
                        >
                            <VaIcon
                                size="small"
                                :class="source.class"
                                aria-hidden="true"
                            >
                                <component :is="source.icon" />
                            </VaIcon>
                            <span>{{ source.label }}</span>
                        </span>
                    </div>
                </div>

                <div
                    v-if="isLoading"
                    class="flex items-center justify-center gap-2 rounded-2xl border border-zinc-700/40 bg-zinc-800/40 py-12 text-sm text-zinc-400"
                    role="status"
                >
                    <VaIcon
                        name="autorenew"
                        size="small"
                        class="animate-spin"
                        aria-hidden="true"
                    />
                    載入中…
                </div>
                <div
                    v-else-if="loadError"
                    class="rounded-2xl border border-rose-400/30 bg-rose-400/10 p-6 text-center text-sm text-rose-200"
                    role="alert"
                >
                    {{ loadError }}
                </div>
                <div
                    v-else-if="!items.length"
                    class="flex flex-col items-center justify-center rounded-2xl border border-zinc-700/40 bg-zinc-800/40 py-16 text-zinc-500"
                >
                    <VaIcon
                        name="fact_check"
                        size="large"
                        class="mb-3 opacity-60"
                        aria-hidden="true"
                    />
                    <p class="text-lg text-zinc-300">沒有符合條件的稽核紀錄</p>
                    <p class="mt-1 text-sm">試著調整日期或篩選條件</p>
                </div>

                <template v-else>
                    <div
                        class="mb-1 hidden grid-cols-[11rem_minmax(0,1fr)_11rem_6rem] items-center gap-3 px-4 text-xs font-semibold tracking-wide text-zinc-500 md:grid"
                        aria-hidden="true"
                    >
                        <span>時間</span>
                        <span>動作 / 目標</span>
                        <span>Actor</span>
                        <span>類別</span>
                    </div>

                    <div class="flex flex-col gap-1.5">
                        <article
                            v-for="(row, index) in rows"
                            :key="`${row.record.time}-${row.record.action}-${index}`"
                            role="button"
                            tabindex="0"
                            :aria-label="`檢視稽核紀錄：${row.record.action}（${formatTime(row.record.time)}）`"
                            class="flex cursor-pointer flex-col gap-2 rounded-xl border border-zinc-700/40 bg-zinc-800/40 px-4 py-3 backdrop-blur-sm transition-all duration-200 hover:-translate-y-0.5 hover:border-[#5bc6a1]/40 hover:bg-zinc-700/40 hover:shadow-[0_8px_32px_rgba(0,0,0,0.35)] focus:outline-none focus-visible:ring-2 focus-visible:ring-sky-300/60 md:grid md:grid-cols-[11rem_minmax(0,1fr)_11rem_6rem] md:items-center md:gap-3 md:py-2.5"
                            @click="openDetail(row.record)"
                            @keydown.enter.prevent="openDetail(row.record)"
                            @keydown.space.prevent="openDetail(row.record)"
                        >
                            <div
                                class="flex items-center justify-between gap-2 md:block"
                            >
                                <time
                                    class="text-xs font-semibold text-zinc-300 tabular-nums"
                                >
                                    {{ formatTime(row.record.time) }}
                                </time>
                                <span
                                    class="md:hidden"
                                    :class="[
                                        chipBase,
                                        categoryChipClass(row.record.category),
                                    ]"
                                >
                                    {{ categoryLabel(row.record.category) }}
                                </span>
                            </div>

                            <div class="min-w-0">
                                <p
                                    class="truncate text-sm font-semibold text-zinc-100"
                                >
                                    {{ row.record.action }}
                                </p>
                                <p
                                    v-if="targetLabel(row.record)"
                                    class="truncate text-xs text-zinc-500"
                                >
                                    {{ targetLabel(row.record) }}
                                </p>
                            </div>

                            <div class="min-w-0">
                                <span
                                    class="flex min-w-0 items-center gap-1.5"
                                    :title="actorLabel(row.record)"
                                >
                                    <img
                                        v-if="row.profile"
                                        :src="row.profile.avatarUrl"
                                        alt=""
                                        class="h-7 w-7 shrink-0 rounded-full bg-zinc-700 object-cover"
                                        loading="lazy"
                                        referrerpolicy="no-referrer"
                                    />
                                    <span
                                        v-else-if="
                                            row.record.actor.kind === 'system'
                                        "
                                        class="flex h-7 w-7 shrink-0 items-center justify-center rounded-full bg-zinc-700 text-zinc-300"
                                        aria-hidden="true"
                                    >
                                        <VaIcon size="small">
                                            <Terminal />
                                        </VaIcon>
                                    </span>
                                    <VaIcon
                                        v-if="row.source"
                                        size="small"
                                        :class="['shrink-0', row.source.class]"
                                        role="img"
                                        :aria-label="row.source.label"
                                    >
                                        <component :is="row.source.icon" />
                                    </VaIcon>
                                    <span
                                        class="truncate text-xs"
                                        :class="
                                            row.profile
                                                ? 'text-zinc-300'
                                                : 'text-zinc-400'
                                        "
                                    >
                                        {{
                                            row.profile
                                                ? profileLabel(row.profile)
                                                : actorLabel(row.record)
                                        }}
                                    </span>
                                </span>
                            </div>

                            <div class="hidden md:block">
                                <span
                                    :class="[
                                        chipBase,
                                        categoryChipClass(row.record.category),
                                    ]"
                                >
                                    {{ categoryLabel(row.record.category) }}
                                </span>
                            </div>
                        </article>
                    </div>

                    <div class="mt-4 flex flex-col items-center gap-2">
                        <button
                            v-if="hasMore"
                            type="button"
                            class="inline-flex items-center justify-center gap-1.5 rounded-full border border-white/10 bg-white/5 px-4 py-2 text-sm font-medium text-zinc-200 transition-colors hover:bg-white/10 hover:text-white focus:outline-none focus-visible:ring-2 focus-visible:ring-sky-300/60 disabled:cursor-not-allowed disabled:opacity-60"
                            :disabled="isLoadingMore"
                            @click="loadMore"
                        >
                            <VaIcon
                                :name="
                                    isLoadingMore ? 'autorenew' : 'expand_more'
                                "
                                size="small"
                                :class="isLoadingMore ? 'animate-spin' : ''"
                                aria-hidden="true"
                            />
                            {{ isLoadingMore ? "載入中…" : "載入更多" }}
                        </button>
                    </div>
                </template>
            </template>
        </section>

        <VaModal
            v-model="detailOpen"
            aria-label="稽核紀錄詳情"
            hide-default-actions
            close-button
            :mobile-fullscreen="false"
            max-width="960px"
            max-height="85vh"
            z-index="4"
            class="audit-detail-modal"
        >
            <div
                v-if="selectedRecord"
                class="flex max-h-[75vh] flex-col gap-4 overflow-y-auto pr-1 text-zinc-200"
            >
                <header class="flex flex-col gap-1 pr-8">
                    <time
                        class="text-xs font-medium text-zinc-400 tabular-nums"
                    >
                        {{ formatTime(selectedRecord.time) }}
                    </time>
                    <h2
                        class="break-words text-lg font-semibold text-neutral-100"
                    >
                        {{ selectedRecord.action }}
                    </h2>
                </header>

                <dl
                    class="grid grid-cols-1 gap-3 rounded-2xl border border-white/10 bg-white/5 p-4 text-sm sm:grid-cols-2"
                >
                    <div class="min-w-0">
                        <dt class="text-xs font-medium text-zinc-500">類別</dt>
                        <dd class="mt-1">
                            <span
                                :class="[
                                    chipBase,
                                    categoryChipClass(selectedRecord.category),
                                ]"
                            >
                                {{ categoryLabel(selectedRecord.category) }}
                            </span>
                        </dd>
                    </div>
                    <div class="min-w-0">
                        <dt class="text-xs font-medium text-zinc-500">Actor</dt>
                        <dd
                            v-if="selectedProfile"
                            class="mt-1 flex flex-wrap items-center gap-2 text-xs text-zinc-200"
                            :title="`${selectedRecord.actor.kind} · ${selectedRecord.actor.id}`"
                        >
                            <img
                                :src="selectedProfile.avatarUrl"
                                alt=""
                                class="h-8 w-8 rounded-full bg-zinc-700 object-cover"
                                loading="lazy"
                                referrerpolicy="no-referrer"
                            />
                            <VaIcon
                                v-if="selectedSource"
                                size="small"
                                :class="selectedSource.class"
                                role="img"
                                :aria-label="selectedSource.label"
                            >
                                <component :is="selectedSource.icon" />
                            </VaIcon>
                            <span class="font-medium">{{
                                profileLabel(selectedProfile)
                            }}</span>
                        </dd>
                        <dd
                            v-else-if="selectedRecord.actor.kind === 'system'"
                            class="mt-1 flex flex-wrap items-center gap-2 text-xs text-zinc-200"
                            :title="`${selectedRecord.actor.kind} · ${selectedRecord.actor.id}`"
                        >
                            <span
                                class="flex h-8 w-8 shrink-0 items-center justify-center rounded-full bg-zinc-700 text-zinc-300"
                                aria-hidden="true"
                            >
                                <VaIcon size="small">
                                    <Terminal />
                                </VaIcon>
                            </span>
                            <VaIcon
                                v-if="selectedSource"
                                size="small"
                                :class="selectedSource.class"
                                role="img"
                                :aria-label="selectedSource.label"
                            >
                                <component :is="selectedSource.icon" />
                            </VaIcon>
                            <span class="break-words font-medium">{{
                                actorLabel(selectedRecord)
                            }}</span>
                        </dd>
                        <dd
                            v-else
                            class="mt-1 break-words font-mono text-xs text-zinc-200"
                        >
                            {{ actorLabel(selectedRecord) }}
                        </dd>
                    </div>
                    <div class="min-w-0">
                        <dt class="text-xs font-medium text-zinc-500">目標</dt>
                        <dd
                            class="mt-1 break-words font-mono text-xs text-zinc-200"
                        >
                            {{ targetLabel(selectedRecord) || "—" }}
                        </dd>
                    </div>
                    <div v-if="selectedRecord.source" class="min-w-0">
                        <dt class="text-xs font-medium text-zinc-500">來源</dt>
                        <dd
                            class="mt-1 break-words font-mono text-xs text-zinc-200"
                        >
                            {{ selectedRecord.source }}
                        </dd>
                    </div>
                    <div v-if="selectedRecord.amount != null" class="min-w-0">
                        <dt class="text-xs font-medium text-zinc-500">數量</dt>
                        <dd
                            class="mt-1 font-mono text-xs text-zinc-200 tabular-nums"
                        >
                            {{ selectedRecord.amount }}
                        </dd>
                    </div>
                    <div v-if="selectedRecord.balance != null" class="min-w-0">
                        <dt class="text-xs font-medium text-zinc-500">餘額</dt>
                        <dd
                            class="mt-1 font-mono text-xs text-zinc-200 tabular-nums"
                        >
                            {{ selectedRecord.balance }}
                        </dd>
                    </div>
                </dl>

                <div class="grid grid-cols-1 gap-3 md:grid-cols-2">
                    <section
                        class="min-w-0 rounded-2xl border border-white/10 bg-zinc-900/40 p-3"
                    >
                        <h3
                            class="mb-2 text-xs font-semibold tracking-wide text-zinc-400"
                        >
                            變更前
                        </h3>
                        <pre
                            v-if="selectedRecord.before != null"
                            class="max-h-64 overflow-auto whitespace-pre-wrap break-words font-mono text-xs text-zinc-300"
                            >{{ prettyJson(selectedRecord.before) }}</pre
                        >
                        <p v-else class="text-sm text-zinc-500">—</p>
                    </section>

                    <section
                        class="min-w-0 rounded-2xl border border-white/10 bg-zinc-900/40 p-3"
                    >
                        <h3
                            class="mb-2 text-xs font-semibold tracking-wide text-zinc-400"
                        >
                            變更後
                        </h3>
                        <pre
                            v-if="selectedRecord.after != null"
                            class="max-h-64 overflow-auto whitespace-pre-wrap break-words font-mono text-xs text-zinc-300"
                            >{{ prettyJson(selectedRecord.after) }}</pre
                        >
                        <p v-else class="text-sm text-zinc-500">—</p>
                    </section>
                </div>

                <section
                    v-if="selectedRecord.extra != null"
                    class="min-w-0 rounded-2xl border border-white/10 bg-zinc-900/40 p-3"
                >
                    <h3
                        class="mb-2 text-xs font-semibold tracking-wide text-zinc-400"
                    >
                        補充資訊
                    </h3>
                    <pre
                        class="max-h-64 overflow-auto whitespace-pre-wrap break-words font-mono text-xs text-zinc-300"
                        >{{ prettyJson(selectedRecord.extra) }}</pre
                    >
                </section>
            </div>
        </VaModal>
    </main>
</template>

<style>
.audit-page {
    min-height: calc(100vh - var(--app-footer-height, 48px));
    min-height: calc(100dvh - var(--app-footer-height, 48px));
    color: #f7f7f8;
    padding: 1.25rem 1rem 1.125rem;
}

/* The app shell reserves 3.5rem above the page for the fixed desktop header. */
@media (min-width: 1024px) {
    .audit-page {
        min-height: calc(100vh - var(--app-footer-height, 48px) - 3.5rem);
        min-height: calc(100dvh - var(--app-footer-height, 48px) - 3.5rem);
    }
}

.audit-filter-panel {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    border: 1px solid rgba(255, 255, 255, 0.08);
    background: linear-gradient(
        135deg,
        rgba(28, 65, 84, 0.94) 0%,
        rgba(20, 70, 100, 0.92) 50%,
        rgba(10, 60, 90, 0.95) 100%
    );
    box-shadow: 0 2px 12px rgba(0, 0, 0, 0.3);
    padding: 0.8rem;
    backdrop-filter: blur(16px);
}

.audit-filter-bar {
    display: grid;
    grid-template-columns:
        minmax(12rem, 1fr) minmax(12rem, 1fr)
        minmax(12rem, 1fr) auto;
    gap: 0.75rem;
    align-items: center;
}

@media (max-width: 1023px) {
    .audit-filter-bar {
        grid-template-columns: repeat(2, minmax(0, 1fr));
    }
}

@media (max-width: 767px) {
    /* The fixed mobile header sits above the page content. */
    .audit-page {
        padding: 3.5rem 0.75rem 0.875rem;
    }

    .audit-filter-panel {
        padding: 0.7rem;
    }

    .audit-filter-bar {
        grid-template-columns: 1fr;
    }
}
</style>

<style scoped>
/* Sizing override — appearance (glassomorphism) comes from
   styles/va-modal-glass.css */
:deep(.va-modal__dialog) {
    max-width: 960px !important;
    width: 95% !important;
    max-height: 85vh !important;
    overflow-y: auto !important;
}
</style>
