<script setup lang="ts">
import { ref } from "vue";
// 這裡改為 import 你配置了攔截器的 axios 實例
import api from "@composables/axios";
import { VaIcon, VaInput, VaModal } from "vuestic-ui";
import SettingCard from "./SettingCard.vue";

const showPenaltyChannelModal = ref(false);
const showCoinChannelModal = ref(false);
const showVoteConfigModal = ref(false);
const showAnonymousEnvelopeModal = ref(false);

const penaltyChannel = ref("");
const coinChannel = ref("");
const voteChannel = ref("");
const voteMessage = ref("");
const anonymousEnvelopeChannel = ref("");

const pillClass =
    "inline-flex w-full items-center justify-start gap-2 rounded-full border border-white/10 bg-white/5 px-4 py-2 text-sm font-medium text-zinc-200 transition-colors hover:bg-white/10 hover:text-white focus:outline-none focus-visible:ring-2 focus-visible:ring-sky-300/60";

// --- 懲罰頻道 ---
async function openPenaltyChannelModal() {
    try {
        const { data } = await api.get("/api/setting/config?id=0");
        penaltyChannel.value = data.value;
        showPenaltyChannelModal.value = true;
    } catch (error) {
        console.error("Failed to fetch penalty channel", error);
    }
}

async function savePenaltyChannel() {
    try {
        await api.post("/api/setting/config", {
            id: 0,
            value: penaltyChannel.value,
        });
        showPenaltyChannelModal.value = false;
    } catch (error) {
        console.error("Failed to save penalty channel", error);
    }
}

// --- 交易所頻道 ---
async function openCoinChannelModal() {
    try {
        const { data } = await api.get("/api/setting/config?id=1");
        coinChannel.value = data.value; // 修正：原代碼誤寫為 penaltyChannel
        showCoinChannelModal.value = true;
    } catch (error) {
        console.error("Failed to fetch coin channel", error);
    }
}

async function saveCoinChannel() {
    try {
        await api.post("/api/setting/config", {
            id: 1,
            value: coinChannel.value,
        });
        showCoinChannelModal.value = false;
    } catch (error) {
        console.error("Failed to save coin channel", error);
    }
}

// --- 投票配置 ---
async function openVoteConfigModal() {
    try {
        // 使用 Promise.all 同時發送請求，效率更高
        const [resChannel, resMsg] = await Promise.all([
            api.get("/api/setting/config?id=2"),
            api.get("/api/setting/config?id=3"),
        ]);
        voteChannel.value = resChannel.data.value;
        voteMessage.value = resMsg.data.value;
        showVoteConfigModal.value = true;
    } catch (error) {
        console.error("Failed to fetch vote config", error);
    }
}

async function saveVoteConfig() {
    try {
        await Promise.all([
            api.post("/api/setting/config", {
                id: 2,
                value: voteChannel.value,
            }),
            api.post("/api/setting/config", {
                id: 3,
                value: voteMessage.value,
            }),
        ]);
        showVoteConfigModal.value = false;
    } catch (error) {
        console.error("Failed to save vote config", error);
    }
}

// --- 匿名信封頻道 ---
async function openAnonymousEnvelopeModal() {
    try {
        const { data } = await api.get("/api/setting/config?id=5");
        anonymousEnvelopeChannel.value = data.value ?? "";
        showAnonymousEnvelopeModal.value = true;
    } catch (error) {
        console.error("Failed to fetch anonymous record channel", error);
    }
}

async function saveAnonymousEnvelopeChannel() {
    try {
        await api.post("/api/setting/config", {
            id: 5,
            value: anonymousEnvelopeChannel.value,
        });
        showAnonymousEnvelopeModal.value = false;
    } catch (error) {
        console.error("Failed to save anonymous record channel", error);
    }
}
</script>

<template>
    <SettingCard
        title="頻道與訊息"
        description="設定 Discord 懲罰頻道、交易所頻道、投票訊息與匿名信封頻道。"
    >
        <div class="flex flex-col gap-2">
            <button
                type="button"
                :class="pillClass"
                @click="openPenaltyChannelModal"
            >
                <VaIcon name="chat" size="small" aria-hidden="true" />
                懲罰頻道
            </button>
            <button
                type="button"
                :class="pillClass"
                @click="openCoinChannelModal"
            >
                <VaIcon
                    name="currency_exchange"
                    size="small"
                    aria-hidden="true"
                />
                交易所頻道
            </button>
            <button
                type="button"
                :class="pillClass"
                @click="openVoteConfigModal"
            >
                <VaIcon name="how_to_vote" size="small" aria-hidden="true" />
                投票頻道與訊息
            </button>
            <button
                type="button"
                :class="pillClass"
                @click="openAnonymousEnvelopeModal"
            >
                <VaIcon name="visibility_off" size="small" aria-hidden="true" />
                匿名信封頻道
            </button>
        </div>
    </SettingCard>

    <VaModal
        v-model="showPenaltyChannelModal"
        aria-label="懲罰頻道設定"
        @ok="savePenaltyChannel"
        ok-text="保存"
        cancel-text="取消"
        :mobile-fullscreen="false"
    >
        <VaInput v-model="penaltyChannel" label="懲罰頻道" class="w-full" />
    </VaModal>

    <VaModal
        v-model="showCoinChannelModal"
        aria-label="交易所頻道設定"
        @ok="saveCoinChannel"
        ok-text="保存"
        cancel-text="取消"
        :mobile-fullscreen="false"
    >
        <VaInput v-model="coinChannel" label="交易所頻道" class="w-full" />
    </VaModal>

    <VaModal
        v-model="showVoteConfigModal"
        aria-label="投票頻道與訊息設定"
        @ok="saveVoteConfig"
        ok-text="保存"
        cancel-text="取消"
        :mobile-fullscreen="false"
    >
        <div class="flex flex-col gap-2">
            <VaInput v-model="voteChannel" label="投票頻道" class="w-full" />
            <VaInput v-model="voteMessage" label="投票訊息" class="w-full" />
        </div>
    </VaModal>

    <VaModal
        v-model="showAnonymousEnvelopeModal"
        aria-label="匿名信封頻道設定"
        @ok="saveAnonymousEnvelopeChannel"
        ok-text="保存"
        cancel-text="取消"
        :mobile-fullscreen="false"
    >
        <VaInput
            v-model="anonymousEnvelopeChannel"
            label="匿名信封頻道 ID（A 傳給 guardian 的私密頻道）"
            class="w-full"
        />
    </VaModal>
</template>
