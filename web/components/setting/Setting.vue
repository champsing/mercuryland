<script setup lang="ts">
import { useAuthState } from "@composables/authState";
import { readAppVersion } from "@composables/appVersion";
import Anonymous from "./Anonymous.vue";
import AuditCard from "./AuditCard.vue";
import Backup from "./Backup.vue";
import Channels from "./Channels.vue";
import ListenerAuth from "./ListenerAuth.vue";

const authState = useAuthState();
const appVersion = readAppVersion();

document.title = "系統設定 - 水星人的夢幻樂園";
</script>

<template>
    <main class="settings-page bg-page-surface">
        <section class="page-content">
            <header class="mb-4 min-w-0">
                <h1 class="text-2xl font-bold text-neutral-100">系統設定</h1>
                <p class="mt-1 text-sm text-zinc-400">
                    僅供管理員使用的系統設定頁面。請透過 Discord
                    驗證登入後再進行相關操作。
                </p>
                <p class="mt-1 font-mono text-xs text-zinc-500">
                    前端版本 {{ appVersion }}
                </p>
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
            <div
                v-else
                class="grid grid-cols-1 gap-2 pb-6 md:grid-cols-2 lg:grid-cols-3 [&>.va-modal-entry]:hidden"
            >
                <Channels />
                <Backup />
                <ListenerAuth />
                <Anonymous />
                <AuditCard />
            </div>
        </section>
    </main>
</template>

<style>
.settings-page {
    min-height: calc(100vh - var(--app-footer-height, 48px));
    min-height: calc(100dvh - var(--app-footer-height, 48px));
    color: #f7f7f8;
    padding: 1.25rem 1rem 1.125rem;
}

/* The app shell reserves 3.5rem above the page for the fixed desktop header. */
@media (min-width: 1024px) {
    .settings-page {
        min-height: calc(100vh - var(--app-footer-height, 48px) - 3.5rem);
        min-height: calc(100dvh - var(--app-footer-height, 48px) - 3.5rem);
    }
}

@media (max-width: 767px) {
    /* The fixed mobile header sits above the page content. */
    .settings-page {
        padding: 3.5rem 0.75rem 0.875rem;
    }
}
</style>
