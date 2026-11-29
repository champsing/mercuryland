<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import api from "@composables/axios";
import {
    VaButton,
    VaCard,
    VaCardContent,
    VaCardTitle,
    VaDataTable,
    VaIcon,
    VaModal,
} from "vuestic-ui";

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
    <VaCard v-if="!DEPRECATED" class="rounded-xl border border-zinc-700">
        <VaCardTitle
            class="px-6 pt-6 !text-xl font-medium text-zinc-200 justify-center"
        >
            匿名頻道
        </VaCardTitle>
        <VaCardContent class="px-6 pb-6 text-sm text-zinc-300">
            <VaButton
                preset="primary"
                color="info"
                class="w-full"
                :loading="isLoading"
                :disabled="isLoading || (!isLoaded && !loadError)"
                @click="isLoaded ? openModal() : fetchAnonymousData()"
            >
                <VaIcon name="chat_bubble" class="mr-1" />
                {{ buttonLabel }}
            </VaButton>
            <p
                v-if="loadError"
                class="mt-2 text-xs text-rose-400"
                role="status"
            >
                {{ loadError }}
            </p>
        </VaCardContent>
    </VaCard>

    <VaCard
        v-else
        class="rounded-xl border border-zinc-700 opacity-60 grayscale"
        aria-disabled="true"
    >
        <VaCardTitle
            class="px-6 pt-6 !text-xl font-medium text-zinc-400 justify-center"
        >
            匿名頻道
        </VaCardTitle>
        <VaCardContent class="px-6 pb-6 text-sm text-zinc-500">
            <VaButton
                preset="primary"
                color="secondary"
                class="w-full"
                disabled
            >
                <VaIcon name="block" class="mr-1" />
                已停用
            </VaButton>
            <p class="mt-2 text-xs text-zinc-500">匿名頻道功能已停用。</p>
        </VaCardContent>
    </VaCard>

    <VaModal
        v-if="!DEPRECATED"
        aria-label="匿名訊息紀錄"
        v-model="showModal"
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
