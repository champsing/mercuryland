<script setup lang="ts">
import {
    isLinkSuccess,
    isListenerResult,
    linkResultMessage,
    parseLinkResultQuery,
} from "@composables/linkResult";
import { computed } from "vue";
import { RouterLink, useRoute } from "vue-router";

document.title = "連結結果 - 水星人的夢幻樂園";

const route = useRoute();
const query = parseLinkResultQuery(route.query);
const success = computed(() => isLinkSuccess(query.status));
const listener = computed(() => isListenerResult(query));
const message = computed(() => linkResultMessage(query.reason));
</script>

<template>
    <main class="flex min-h-[60vh] items-center justify-center px-4">
        <div
            class="w-full max-w-md rounded-2xl border border-white/10 bg-white/5 p-6 text-center text-slate-100"
        >
            <template v-if="success">
                <template v-if="listener">
                    <h1 class="text-xl font-bold">YouTube 監聽器授權完成</h1>
                    <p class="mt-2 text-sm leading-relaxed text-slate-300">
                        監聽器已取得新的授權權杖，之後會自動使用新的權杖讀取直播聊天室。
                    </p>
                </template>
                <template v-else>
                    <h1 class="text-xl font-bold">連結成功</h1>
                    <p class="mt-2 text-sm text-slate-300">
                        已將您的帳號連結至 YouTube 頻道：
                    </p>
                    <p class="mt-2 break-all font-mono text-sm text-sky-300">
                        {{ query.channel ?? "未提供頻道 ID" }}
                    </p>
                </template>
            </template>
            <template v-else>
                <h1 class="text-xl font-bold">連結失敗</h1>
                <p class="mt-2 text-sm leading-relaxed text-rose-300">
                    {{ message }}
                </p>
            </template>
            <RouterLink
                v-if="success && listener"
                to="/settings"
                class="mt-6 inline-flex items-center justify-center rounded-2xl bg-sky-500 px-5 py-2.5 text-sm font-semibold text-white transition-colors hover:bg-sky-400"
            >
                前往設定
            </RouterLink>
            <RouterLink
                v-else
                to="/profile"
                class="mt-6 inline-flex items-center justify-center rounded-2xl bg-sky-500 px-5 py-2.5 text-sm font-semibold text-white transition-colors hover:bg-sky-400"
            >
                回到個人頁
            </RouterLink>
        </div>
    </main>
</template>
