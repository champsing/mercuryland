<script setup lang="ts">
import { useAuthState } from "@composables/authState";
import { RouterLink } from "vue-router";
import { VaIcon } from "vuestic-ui";

document.title = "個人頁 - 水星人的夢幻樂園";

const authState = useAuthState();
</script>

<template>
    <main class="flex min-h-[60vh] items-start justify-center px-4 py-10">
        <div
            class="w-full max-w-xl rounded-2xl border border-white/10 bg-white/5 p-6 text-slate-100"
        >
            <div
                v-if="!authState.isResolved"
                class="text-sm text-zinc-400"
                role="status"
            >
                正在確認登入狀態…
            </div>
            <div v-else-if="!authState.isAuthenticated" role="status">
                <h1 class="text-2xl font-bold">個人頁</h1>
                <p class="mt-2 text-sm text-zinc-400">
                    請先登入，即可在此查看您的 Discord
                    帳號資訊（可透過右上角或選單的「登入」完成 Discord 登入）。
                </p>
            </div>
            <div v-else class="flex flex-col items-center gap-3 text-center">
                <img
                    v-if="authState.avatarUrl"
                    :src="authState.avatarUrl"
                    alt="Discord 頭像"
                    class="h-24 w-24 rounded-full border border-white/15 object-cover"
                    referrerpolicy="no-referrer"
                />
                <div class="flex flex-wrap items-center justify-center gap-2">
                    <h1 class="text-2xl font-bold">
                        {{ authState.username || "Discord 使用者" }}
                    </h1>
                    <span
                        v-if="authState.admin"
                        class="inline-flex items-center gap-1 rounded-full border border-amber-300/30 bg-amber-300/10 px-2.5 py-0.5 text-xs font-medium text-amber-200"
                    >
                        <VaIcon name="shield" size="small" aria-hidden="true" />
                        管理員
                    </span>
                </div>
                <p
                    v-if="authState.youtube"
                    class="text-sm leading-relaxed text-zinc-300"
                >
                    已連結 YouTube 頻道：<span
                        class="font-semibold text-zinc-100"
                        >{{ authState.youtube.name }}</span
                    >
                </p>
                <p v-else class="text-sm leading-relaxed text-zinc-400">
                    尚未連結 YouTube 頻道。
                </p>
                <RouterLink
                    to="/link"
                    class="mt-2 inline-flex items-center justify-center gap-2 rounded-2xl bg-[#5bc6a1] px-5 py-2.5 text-sm font-semibold text-zinc-900 transition-colors hover:bg-[#3db088]"
                >
                    <VaIcon name="link" size="small" aria-hidden="true" />
                    連結 YouTube
                </RouterLink>
            </div>
        </div>
    </main>
</template>
