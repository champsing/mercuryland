<script setup lang="ts">
import { useAuthState } from "@/composables/authState";
import {
    PenItem,
    fetchPenaltyDetail,
    stateString,
} from "@/composables/penalty";
import { formatDate, parseDate } from "@/composables/utils";
import api from "@composables/axios";
import { reactive, ref } from "vue";
import { VaButton, VaModal, VaTab, VaTabs } from "vuestic-ui";
import Detail from "./tabs/Detail.vue";
import History from "./tabs/History.vue";
import Status from "./tabs/Status.vue";

const emit = defineEmits<{
    (event: "updated"): void;
    (event: "deleted"): void;
}>();

const authState = useAuthState();

const showModal = ref(false);
const activeTab = ref<"status" | "detail" | "history">("status");

// ---------- 狀態 ----------
const statusForm = reactive({
    id: 0,
    date: new Date(),
    name: "",
    state: 0,
});
const isSavingstatus = ref(false);
const statusError = ref<string | null>(null);
const statusSuccess = ref<string | null>(null);

const stateOptions = [
    { value: 0, text: stateString(0) },
    { value: 1, text: stateString(1) },
    { value: 2, text: stateString(2) },
    { value: 3, text: stateString(3) },
    { value: 4, text: stateString(4) },
];

// ---------- 详情 ----------
const detailContent = ref("");
const isSavingDetail = ref(false);
const detailError = ref<string | null>(null);
const detailSuccess = ref<string | null>(null);

// ---------- 历史 ----------
interface HistoryEntry {
    state: number;
    date: Date;
}
const historyEntries = ref<HistoryEntry[]>([]);
const isSavingHistory = ref(false);
const historyError = ref<string | null>(null);
const historySuccess = ref<string | null>(null);

// ---------- 删除确认 ----------
const showDeleteConfirm = ref(false);
const isDeleting = ref(false);
const deleteError = ref<string | null>(null);

// ---------- 打开 Modal ----------
async function open(penalty: PenItem) {
    if (!authState.isAuthenticated) return;

    // 1. 先用清單資料立即填入，Modal 不必等第二次請求。
    statusForm.id = penalty.id;
    statusForm.date = parseDate(penalty.date);
    statusForm.name = penalty.name;
    statusForm.state = penalty.state;

    // 2. 填入詳情與歷史，避免舊資料殘留。
    detailContent.value = penalty.detail ?? "";
    historyEntries.value = penalty.history.map(([state, dateStr]) => ({
        state,
        date: parseDate(dateStr),
    }));

    // 3. 重置所有狀態
    statusError.value = null;
    statusSuccess.value = null;
    detailError.value = null;
    detailSuccess.value = null;
    historyError.value = null;
    historySuccess.value = null;
    deleteError.value = null;
    showDeleteConfirm.value = false;
    activeTab.value = "status";
    showModal.value = true;

    // 4. 重新讀取一次，縮小以清單舊資料覆蓋他人更新的機會。
    const openedId = penalty.id;
    try {
        const fresh = await fetchPenaltyDetail(openedId);
        // 使用者可能已關閉 Modal 或改開另一筆懲罰。
        if (!showModal.value || statusForm.id !== openedId) return;
        detailContent.value = fresh.detail ?? "";
        historyEntries.value = fresh.history.map(([state, dateStr]) => ({
            state,
            date: parseDate(dateStr),
        }));
    } catch (error) {
        console.error("Failed to refresh penalty detail", error);
        // 保留清單上的資料。
    }
}

// ---------- 保存各标签 ----------
async function savestatus() {
    if (isSavingstatus.value || !authState.isAuthenticated) return;
    const token = localStorage.getItem("token");
    if (!token) {
        statusError.value = "請先登入管理員帳號";
        return;
    }
    if (!statusForm.date || !statusForm.name.trim()) {
        statusError.value = "請填寫日期和內容";
        return;
    }
    try {
        isSavingstatus.value = true;
        statusError.value = null;
        statusSuccess.value = null;
        await api.post("/api/penalty/update", {
            token,
            id: statusForm.id,
            date: formatDate(statusForm.date),
            name: statusForm.name.trim(),
            state: statusForm.state,
        });
        statusSuccess.value = "更新成功";
        emit("updated");
        setTimeout(() => (showModal.value = false), 600);
    } catch (error) {
        console.error(error);
        statusError.value = "更新失敗，請稍後再試";
    } finally {
        isSavingstatus.value = false;
    }
}

async function saveDetail() {
    if (isSavingDetail.value || !authState.isAuthenticated) return;
    const token = localStorage.getItem("token");
    if (!token) {
        detailError.value = "請先登入管理員帳號";
        return;
    }
    try {
        isSavingDetail.value = true;
        detailError.value = null;
        detailSuccess.value = null;
        await api.post("/api/penalty/detail/update", {
            token,
            id: statusForm.id,
            detail: detailContent.value,
        });
        detailSuccess.value = "更新成功";
        emit("updated");
    } catch (error) {
        console.error(error);
        detailError.value = "更新失敗，請稍後再試";
    } finally {
        isSavingDetail.value = false;
    }
}

async function saveHistory() {
    if (isSavingHistory.value || !authState.isAuthenticated) return;
    const token = localStorage.getItem("token");
    if (!token) {
        historyError.value = "請先登入管理員帳號";
        return;
    }
    try {
        isSavingHistory.value = true;
        historyError.value = null;
        historySuccess.value = null;
        const sorted = [...historyEntries.value].sort(
            (a, b) => a.date.getTime() - b.date.getTime(),
        );
        const historyPayload = sorted.map(({ state, date }) => [
            state,
            formatDate(date),
        ]);
        await api.post("/api/penalty/history/update", {
            token,
            id: statusForm.id,
            history: historyPayload,
        });
        historySuccess.value = "更新成功";
        emit("updated");
    } catch (error) {
        console.error(error);
        historyError.value = "更新失敗，請稍後再試";
    } finally {
        isSavingHistory.value = false;
    }
}

async function deletePenalty() {
    if (isDeleting.value || !authState.isAuthenticated) return;
    const token = localStorage.getItem("token");
    if (!token) {
        deleteError.value = "請先登入管理員帳號";
        return;
    }
    try {
        isDeleting.value = true;
        deleteError.value = null;
        await api.post("/api/penalty/delete", {
            token,
            id: statusForm.id,
        });
        emit("deleted");
        showDeleteConfirm.value = false;
        showModal.value = false;
    } catch (error) {
        console.error(error);
        deleteError.value = "刪除失敗，請稍後再試";
    } finally {
        isDeleting.value = false;
    }
}

defineExpose({ open });
</script>

<template>
    <VaModal
        aria-label="編輯懲罰"
        v-model="showModal"
        hide-default-actions
        close-button
        :mobile-fullscreen="false"
        no-outside-dismiss
        size="small"
    >
        <div
            class="p-2 w-full max-h-[80vh] flex flex-col gap-4 text-slate-800 dark:text-slate-100"
        >
            <VaTabs v-model="activeTab" color="#a3e635" center>
                <template #tabs>
                    <VaTab name="status" color="#a3e635">狀態資料</VaTab>
                    <VaTab name="detail" color="#a3e635">詳情</VaTab>
                    <VaTab name="history" color="#a3e635">歷史</VaTab>
                </template>
            </VaTabs>

            <div class="flex-1 overflow-y-auto custom-scrollbar pr-1 pt-4">
                <Status
                    v-if="activeTab === 'status'"
                    v-model:date="statusForm.date"
                    v-model:name="statusForm.name"
                    v-model:state="statusForm.state"
                    :state-options="stateOptions"
                    :saving="isSavingstatus"
                    :error="statusError"
                    :success="statusSuccess"
                    @save="savestatus"
                    @delete="showDeleteConfirm = true"
                    @cancel="showModal = false"
                />

                <Detail
                    v-if="activeTab === 'detail'"
                    v-model:detail="detailContent"
                    :saving="isSavingDetail"
                    :error="detailError"
                    :success="detailSuccess"
                    @save="saveDetail"
                    @back="activeTab = 'status'"
                />

                <History
                    v-if="activeTab === 'history'"
                    v-model:entries="historyEntries"
                    :state-options="stateOptions"
                    :saving="isSavingHistory"
                    :error="historyError"
                    :success="historySuccess"
                    @save="saveHistory"
                    @back="activeTab = 'status'"
                />
            </div>
        </div>

        <!-- 删除确认弹窗 -->
        <VaModal
            aria-label="刪除懲罰確認"
            v-model="showDeleteConfirm"
            hide-default-actions
            close-button
            :mobile-fullscreen="false"
            max-width="200px"
        >
            <div class="flex flex-col gap-4 p-2">
                <div class="text-lg font-semibold text-zinc-200">確認刪除</div>
                <p class="text-sm text-zinc-300">
                    確定要刪除這個懲罰嗎？此操作無法復原。
                </p>
                <p v-if="deleteError" class="text-sm text-red-400">
                    {{ deleteError }}
                </p>
                <div class="flex justify-end gap-2">
                    <VaButton
                        color="secondary"
                        @click="showDeleteConfirm = false"
                    >
                        取消
                    </VaButton>
                    <VaButton
                        color="danger"
                        :disabled="isDeleting"
                        @click="deletePenalty"
                    >
                        {{ isDeleting ? "刪除中..." : "刪除" }}
                    </VaButton>
                </div>
            </div>
        </VaModal>
    </VaModal>
</template>

<style scoped>
/* Sizing overrides — appearance (glassomorphism) comes from
   styles/va-modal-glass.css */
:deep(.va-modal__dialog) {
    max-width: 680px !important;
    width: 95% !important;
}

/* 嵌套刪除確認彈窗維持較小尺寸 */
:deep(.va-modal__child .va-modal__dialog) {
    max-width: 360px !important;
}

/* Custom Scrollbar */
.custom-scrollbar::-webkit-scrollbar {
    width: 6px;
}
.custom-scrollbar::-webkit-scrollbar-track {
    background: transparent;
}
.custom-scrollbar::-webkit-scrollbar-thumb {
    @apply bg-slate-500/20 hover:bg-slate-500/40 dark:bg-slate-400/15 dark:hover:bg-slate-400/35 rounded-full;
}
</style>
