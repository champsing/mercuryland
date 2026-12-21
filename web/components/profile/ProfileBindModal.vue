<script setup lang="ts">
import api from "@composables/axios";
import { BrandDiscord, BrandGoogle } from "@vicons/tabler";
import { ref, watch } from "vue";
import { VaIcon, VaModal } from "vuestic-ui";

const props = defineProps<{ modelValue: boolean }>();

const emit = defineEmits<{
    (e: "update:modelValue", value: boolean): void;
}>();

const starting = ref<"discord" | "google" | null>(null);
const errorMessage = ref("");

// Reset the per-open state each time the modal opens so a previous failure
// does not linger when the user comes back for another try.
watch(
    () => props.modelValue,
    (open) => {
        if (open) {
            starting.value = null;
            errorMessage.value = "";
        }
    },
);

/** Ask the backend for the provider's authorize URL (the backend binds it to
 *  a one-time link intent tied to our Discord login) and follow it. */
async function startLink(provider: "discord" | "google") {
    if (starting.value) return;
    starting.value = provider;
    errorMessage.value = "";
    try {
        const response = await api.post<{ url: string }>("/v1/link/start", {
            provider,
        });
        // The OAuth provider takes over from here; the backend redirects back
        // to /link/result once the flow finishes.
        window.location.assign(response.data.url);
    } catch (error) {
        console.error("Failed to start the link flow:", error);
        const status = (error as { response?: { status?: number } })?.response
            ?.status;
        errorMessage.value =
            status === 409
                ? "2 小時內只能綁定一次，請稍後再試。"
                : status === 503
                  ? "連結功能尚未設定"
                  : "無法開始綁定，請稍後再試。";
        starting.value = null;
    }
}

function close() {
    emit("update:modelValue", false);
}
</script>

<template>
    <VaModal
        :model-value="modelValue"
        hide-default-actions
        close-button
        :mobile-fullscreen="false"
        max-width="460px"
        aria-label="綁定 YouTube 頻道"
        @update:model-value="emit('update:modelValue', $event)"
    >
        <div class="flex flex-col gap-4 p-4 text-slate-100 sm:p-5">
            <h3 class="text-xl font-bold">綁定 YouTube 頻道</h3>
            <p class="text-sm leading-relaxed text-slate-300">
                綁定後在 YouTube
                直播聊天室留言即可累積水星幣。請選擇以下任一方式完成綁定。
            </p>
            <div class="flex flex-col gap-3 sm:flex-row">
                <button
                    type="button"
                    class="inline-flex flex-1 items-center justify-center gap-2 rounded-2xl bg-[#5bc6a1] px-5 py-2.5 text-sm font-semibold text-zinc-900 transition-colors hover:bg-[#3db088] focus:outline-none focus-visible:ring-2 focus-visible:ring-sky-300/60 disabled:cursor-not-allowed disabled:opacity-60"
                    :disabled="starting !== null"
                    @click="startLink('discord')"
                >
                    <VaIcon size="small" aria-hidden="true">
                        <BrandDiscord />
                    </VaIcon>
                    {{
                        starting === "discord" ? "綁定中…" : "使用 Discord 綁定"
                    }}
                </button>
                <button
                    type="button"
                    class="inline-flex flex-1 items-center justify-center gap-2 rounded-2xl border border-white/15 bg-white/5 px-5 py-2.5 text-sm font-semibold text-slate-100 transition-colors hover:bg-white/10 focus:outline-none focus-visible:ring-2 focus-visible:ring-sky-300/60 disabled:cursor-not-allowed disabled:opacity-60"
                    :disabled="starting !== null"
                    @click="startLink('google')"
                >
                    <VaIcon size="small" aria-hidden="true">
                        <BrandGoogle />
                    </VaIcon>
                    {{ starting === "google" ? "綁定中…" : "使用 Google 綁定" }}
                </button>
            </div>
            <p v-if="errorMessage" class="text-sm text-rose-300" role="alert">
                {{ errorMessage }}
            </p>
            <div class="flex items-center justify-end">
                <button
                    type="button"
                    class="rounded-2xl border border-white/10 px-4 py-2 text-sm font-medium text-zinc-300 transition-colors hover:bg-white/10 focus:outline-none focus-visible:ring-2 focus-visible:ring-sky-300/60"
                    @click="close"
                >
                    取消
                </button>
            </div>
        </div>
    </VaModal>
</template>
