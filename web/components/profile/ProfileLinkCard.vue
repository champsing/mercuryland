<script setup lang="ts">
import {
    formatCooldown,
    unlinkChannel,
    type ProfileMe,
} from "@composables/profile";
import { computed, ref } from "vue";
import { RouterLink } from "vue-router";
import { VaIcon, VaModal } from "vuestic-ui";

const props = defineProps<{ me: ProfileMe }>();

const emit = defineEmits<{
    (e: "unlinked"): void;
}>();

const linked = computed(() => props.me.youtube !== null);
const cooldownText = computed(() =>
    formatCooldown(props.me.link_cooldown_remaining_secs),
);

const showUnlinkModal = ref(false);
const unlinking = ref(false);
const unlinkError = ref("");

async function confirmUnlink() {
    if (unlinking.value) return;
    unlinking.value = true;
    unlinkError.value = "";
    try {
        await unlinkChannel();
        showUnlinkModal.value = false;
        emit("unlinked");
    } catch (error) {
        console.error("Failed to unlink the YouTube channel:", error);
        unlinkError.value =
            "解除綁定失敗，請稍後再試；若問題持續請聯絡管理員。";
    } finally {
        unlinking.value = false;
    }
}
</script>

<template>
    <section
        class="flex flex-col rounded-2xl border border-white/10 bg-white/5 p-6 text-slate-100"
        aria-label="YouTube 頻道綁定"
    >
        <h2 class="text-lg font-semibold">YouTube 頻道綁定</h2>
        <p
            class="mt-3 inline-flex items-center gap-1.5 text-sm font-medium"
            :class="linked ? 'text-emerald-300' : 'text-zinc-400'"
            role="status"
        >
            <VaIcon
                :name="linked ? 'link' : 'link_off'"
                size="small"
                aria-hidden="true"
            />
            {{ linked ? `已綁定頻道：${me.youtube?.name}` : "尚未綁定" }}
        </p>
        <p
            v-if="cooldownText"
            class="mt-1.5 text-xs leading-relaxed text-amber-200"
        >
            {{ cooldownText }}後可重新綁定
        </p>

        <div class="mt-4 flex flex-wrap items-center gap-3">
            <RouterLink
                to="/link"
                class="inline-flex items-center justify-center gap-2 rounded-2xl bg-[#5bc6a1] px-5 py-2.5 text-sm font-semibold text-zinc-900 transition-colors hover:bg-[#3db088] focus:outline-none focus-visible:ring-2 focus-visible:ring-sky-300/60"
            >
                <VaIcon name="link" size="small" aria-hidden="true" />
                前往綁定頁
            </RouterLink>
            <button
                v-if="linked"
                type="button"
                class="inline-flex items-center justify-center gap-2 rounded-2xl border border-rose-400/40 px-5 py-2.5 text-sm font-semibold text-rose-300 transition-colors hover:bg-rose-400/10 focus:outline-none focus-visible:ring-2 focus-visible:ring-rose-300/60"
                @click="showUnlinkModal = true"
            >
                <VaIcon name="link_off" size="small" aria-hidden="true" />
                解除綁定
            </button>
        </div>

        <VaModal
            v-model="showUnlinkModal"
            hide-default-actions
            close-button
            :mobile-fullscreen="false"
            max-width="440px"
            aria-label="解除綁定"
        >
            <div class="flex flex-col gap-4 p-4 text-slate-100 sm:p-5">
                <h3 class="text-xl font-bold">解除綁定</h3>
                <p class="text-sm leading-relaxed text-slate-300">
                    確定要解除綁定嗎？此操作會解除您的 Discord 帳號與 YouTube
                    頻道的連結，之後在直播聊天室留言將不再累積水星幣。解除綁定不會重置綁定冷卻時間。
                </p>
                <p
                    v-if="unlinkError"
                    class="text-sm text-rose-300"
                    role="alert"
                >
                    {{ unlinkError }}
                </p>
                <div class="flex items-center justify-end gap-3">
                    <button
                        type="button"
                        class="rounded-2xl border border-white/10 px-4 py-2 text-sm font-medium text-zinc-300 transition-colors hover:bg-white/10 focus:outline-none focus-visible:ring-2 focus-visible:ring-sky-300/60 disabled:cursor-not-allowed disabled:opacity-60"
                        :disabled="unlinking"
                        @click="showUnlinkModal = false"
                    >
                        取消
                    </button>
                    <button
                        type="button"
                        class="inline-flex items-center justify-center gap-2 rounded-2xl bg-rose-500 px-4 py-2 text-sm font-semibold text-white transition-colors hover:bg-rose-400 focus:outline-none focus-visible:ring-2 focus-visible:ring-rose-300/60 disabled:cursor-not-allowed disabled:opacity-60"
                        :disabled="unlinking"
                        @click="confirmUnlink"
                    >
                        <VaIcon
                            name="link_off"
                            size="small"
                            aria-hidden="true"
                        />
                        {{ unlinking ? "解除中…" : "解除綁定" }}
                    </button>
                </div>
            </div>
        </VaModal>
    </section>
</template>
