<script setup lang="ts">
import { useAuthState } from "@composables/authState";
import {
    fetchProfileMe,
    fetchProfileTransactions,
    PROFILE_PAGE_SIZE,
    type ProfileMe,
    type ProfileTransaction,
} from "@composables/profile";
import { ref, watch } from "vue";
import { VaProgressCircle } from "vuestic-ui";
import ProfileCoinCard from "./ProfileCoinCard.vue";
import ProfileIdentityCard from "./ProfileIdentityCard.vue";
import ProfileLinkCard from "./ProfileLinkCard.vue";
import ProfileShopCard from "./ProfileShopCard.vue";

document.title = "個人頁 - 水星人的夢幻樂園";

const authState = useAuthState();

// ---- 個人資料（GET /v1/profile/me）----
const me = ref<ProfileMe | null>(null);
const loading = ref(false);
const error = ref("");

// ---- 交易紀錄（GET /v1/profile/transactions，分頁）----
const transactions = ref<ProfileTransaction[]>([]);
const transactionsTotal = ref(0);
const loadingMore = ref(false);
const moreError = ref("");

/** 載入個人資料與第一頁交易紀錄；共用一組載入／錯誤狀態與一顆「重試」。 */
async function loadProfile() {
    loading.value = true;
    error.value = "";
    try {
        const [profile, firstPage] = await Promise.all([
            fetchProfileMe(),
            fetchProfileTransactions(PROFILE_PAGE_SIZE, 0),
        ]);
        me.value = profile;
        transactions.value = firstPage.items;
        transactionsTotal.value = firstPage.total;
    } catch (err) {
        console.error("Failed to load the profile:", err);
        me.value = null;
        transactions.value = [];
        transactionsTotal.value = 0;
        error.value =
            "無法載入個人頁資料，請稍後再試；若問題持續請聯絡管理員。";
    } finally {
        loading.value = false;
    }
}

/** 接在已載入筆數之後抓下一頁交易紀錄（offset = 目前已載入筆數）。 */
async function loadMoreTransactions() {
    if (loadingMore.value) return;
    loadingMore.value = true;
    moreError.value = "";
    try {
        const page = await fetchProfileTransactions(
            PROFILE_PAGE_SIZE,
            transactions.value.length,
        );
        transactions.value = [...transactions.value, ...page.items];
        transactionsTotal.value = page.total;
    } catch (err) {
        console.error("Failed to load more transactions:", err);
        moreError.value = "無法載入更多交易紀錄，請稍後再試。";
    } finally {
        loadingMore.value = false;
    }
}

/** 解除綁定成功後重新抓取個人資料（ProfileLinkCard emit `unlinked`）。 */
async function reloadMe() {
    try {
        me.value = await fetchProfileMe();
    } catch (err) {
        console.error("Failed to reload the profile:", err);
        error.value =
            "已解除綁定，但無法重新載入個人頁資料，請重試或重新整理頁面。";
    }
}

// App 外殼的登入 tick 會在掛載後把登入狀態填回 authState，
// 等它回報已登入時才載入資料。
watch(
    () => authState.isAuthenticated,
    (authenticated) => {
        if (authenticated) void loadProfile();
    },
    { immediate: true },
);
</script>

<template>
    <main class="flex min-h-[60vh] items-start justify-center px-4 py-10">
        <div
            v-if="!authState.isResolved"
            class="w-full max-w-xl rounded-2xl border border-white/10 bg-white/5 p-6 text-slate-100"
            role="status"
        >
            <div class="flex items-center gap-3">
                <VaProgressCircle size="small" aria-hidden="true" />
                <p class="text-sm text-zinc-400">正在確認登入狀態…</p>
            </div>
        </div>
        <div
            v-else-if="!authState.isAuthenticated"
            class="w-full max-w-xl rounded-2xl border border-white/10 bg-white/5 p-6 text-slate-100"
            role="status"
        >
            <h1 class="text-2xl font-bold">個人頁</h1>
            <p class="mt-2 text-sm text-zinc-400">
                請先登入，即可在此查看您的 Discord
                帳號資訊（可透過右上角或選單的「登入」完成 Discord 登入）。
            </p>
        </div>
        <div v-else class="w-full max-w-5xl">
            <div
                v-if="loading"
                class="rounded-2xl border border-white/10 bg-white/5 p-6 text-slate-100"
                role="status"
            >
                <div class="flex items-center gap-3">
                    <VaProgressCircle size="small" aria-hidden="true" />
                    <p class="text-sm text-zinc-400">正在載入個人頁資料…</p>
                </div>
            </div>
            <div
                v-else-if="error"
                class="rounded-2xl border border-white/10 bg-white/5 p-6 text-slate-100"
                role="alert"
            >
                <p class="text-sm leading-relaxed text-rose-300">
                    {{ error }}
                </p>
                <button
                    type="button"
                    class="mt-4 inline-flex items-center justify-center rounded-2xl bg-[#5bc6a1] px-5 py-2.5 text-sm font-semibold text-zinc-900 transition-colors hover:bg-[#3db088] focus:outline-none focus-visible:ring-2 focus-visible:ring-sky-300/60"
                    @click="loadProfile"
                >
                    重試
                </button>
            </div>
            <div
                v-else-if="me"
                class="grid grid-cols-1 items-stretch gap-4 lg:grid-cols-2"
            >
                <div class="flex flex-col gap-4">
                    <ProfileIdentityCard />
                    <ProfileLinkCard :me="me" @unlinked="reloadMe" />
                </div>
                <ProfileCoinCard :coin="me.coin" :sponsor="me.sponsor" />
                <ProfileShopCard
                    class="lg:col-span-2"
                    :items="transactions"
                    :total="transactionsTotal"
                    :loading="loadingMore"
                    :error="moreError"
                    @load-more="loadMoreTransactions"
                />
            </div>
        </div>
    </main>
</template>
