<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import api from "@composables/axios";
import { VaDataTable, VaIcon, VaModal } from "vuestic-ui";
import SettingCard from "./SettingCard.vue";

interface AnonymousEntry {
    id: number;
    author_id: number;
    nickname: string;
    avatar: string;
    updated_at: string;
}

// [DEPRECATED 2026-11] 匿名頻道功能已停用。模組保留在設定頁作為歷史紀錄，
// 但顯示為灰色停用狀態，也不再呼叫 /api/anonymous/list。
const DEPRECATED = true;

const showModal = ref(false);
const anonymousData = ref<AnonymousEntry[]>([]);
const isLoading = ref(true);
const isLoaded = ref(false);
const loadError = ref("");

async function fetchAnonymousData() {
    // The list endpoint requires an admin token; never request it without one.
    if (!localStorage.getItem("token")) {
        isLoading.value = false;
        isLoaded.value = false;
        loadError.value = "尚未登入，無法載入匿名訊息。請重新登入後再試。";
        return;
    }

    try {
        isLoading.value = true;
        loadError.value = "";
        const response = await api.get(`/api/anonymous/list`);
        // Sort by ID in descending order (newest first)
        anonymousData.value = response.data.sort(
            (a: AnonymousEntry, b: AnonymousEntry) => b.id - a.id,
        );
        isLoaded.value = true;
    } catch (error) {
        console.error("Failed to fetch anonymous data", error);
        isLoaded.value = false;
        loadError.value = "匿名訊息載入失敗，請稍後再試。";
    } finally {
        isLoading.value = false;
    }
}

const buttonLabel = computed(() => {
    if (isLoading.value) return "載入中…";
    return isLoaded.value ? "訊息紀錄" : "重新載入";
});

function openModal() {
    showModal.value = true;
}

// Pre-load data when component mounts
onMounted(() => {
    if (!DEPRECATED) fetchAnonymousData();
});

const columns = [
    {
        key: "avatar",
        label: "頭像",
        thAlign: "center" as const,
        tdAlign: "center" as const,
        sortable: false,
        width: 80,
    },
    {
        key: "nickname",
        label: "暱稱",
        thAlign: "center" as const,
        tdAlign: "center" as const,
        sortable: true,
    },
    {
        key: "author_id",
        label: "使用者",
        thAlign: "center" as const,
        tdAlign: "center" as const,
        sortable: true,
    },
    {
        key: "id",
        label: "訊息 ID",
        thAlign: "center" as const,
        tdAlign: "center" as const,
        sortable: true,
        width: 100,
    },
    {
        key: "updated_at",
        label: "傳送時間",
        thAlign: "center" as const,
        tdAlign: "center" as const,
        sortable: true,
        width: 180,
    },
];
</script>

<template>
    <SettingCard
        v-if="!DEPRECATED"
        title="匿名頻道"
        description="檢視匿名訊息紀錄。"
    >
        <button
            type="button"
            class="inline-flex w-full items-center justify-center gap-2 rounded-full border border-white/10 bg-white/5 px-4 py-2 text-sm font-medium text-zinc-200 transition-colors hover:bg-white/10 hover:text-white focus:outline-none focus-visible:ring-2 focus-visible:ring-sky-300/60 disabled:cursor-not-allowed disabled:opacity-60"
            :disabled="isLoading || (!isLoaded && !loadError)"
            @click="isLoaded ? openModal() : fetchAnonymousData()"
        >
            <VaIcon
                :name="isLoading ? 'autorenew' : 'chat_bubble'"
                size="small"
                :class="isLoading ? 'animate-spin' : ''"
                aria-hidden="true"
            />
            {{ buttonLabel }}
        </button>
        <p v-if="loadError" class="mt-2 text-xs text-rose-400" role="status">
            {{ loadError }}
        </p>
    </SettingCard>

    <SettingCard
        v-else
        title="匿名頻道"
        description="此功能已於 2026-11 停用，僅保留歷史紀錄。"
        tone="muted"
        aria-disabled="true"
    >
        <button
            type="button"
            disabled
            class="inline-flex w-full cursor-not-allowed items-center justify-center gap-2 rounded-full border border-white/10 bg-white/5 px-4 py-2 text-sm font-medium text-zinc-400"
        >
            <VaIcon name="block" size="small" aria-hidden="true" />
            已停用
        </button>
        <p class="mt-2 text-xs text-zinc-500">匿名頻道功能已停用。</p>
    </SettingCard>

    <VaModal
        v-if="!DEPRECATED"
        v-model="showModal"
        aria-label="匿名訊息紀錄"
        max-width="800px"
        close-button
        :mobile-fullscreen="false"
        :hide-default-actions="true"
    >
        <template #header>
            <h2 class="text-lg font-semibold">匿名訊息紀錄</h2>
        </template>
        <VaDataTable
            :items="anonymousData"
            :columns="columns"
            style="
                --va-data-table-hover-color: #357286;
                --va-data-table-thead-background: var(--va-background-element);
                --va-data-table-thead-border: 0;
            "
            hoverable
        >
            <template #cell(avatar)="{ value }">
                <img
                    v-if="value"
                    :src="value"
                    alt="Avatar"
                    class="w-8 h-8 rounded-full mx-auto"
                />
                <div
                    v-else
                    class="w-8 h-8 rounded-full bg-gray-500 mx-auto flex items-center justify-center text-xs text-white"
                >
                    ?
                </div>
            </template>
            <template #cell(updated_at)="{ value }">
                {{ new Date(value).toLocaleString("zh-TW") }}
            </template>
        </VaDataTable>
    </VaModal>
</template>

<style scoped>
:deep(.va-data-table__thead) {
    background-color: var(--va-background-element);
}
</style>
