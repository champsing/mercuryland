<script setup lang="ts">
import { computed, reactive, ref, watch } from "vue";
import {
    VaButton,
    VaChip,
    VaDateInput,
    VaInput,
    VaModal,
    VaSelect,
    VaTimeInput,
    VaIcon,
} from "vuestic-ui";
import api from "@composables/axios";
import { formatDate, parseDate } from "@/composables/utils";
import {
    describeVodSaveError,
    normalizeVideoLink,
    timeDateToHMS,
    useVodMetadataAutofill,
} from "@composables/vodMetadata";
import { Robot as FaRobot } from "@vicons/fa";
import { useAuthState } from "@/composables/authState";

const props = defineProps<{
    tagList: string[];
}>();

const emit = defineEmits<{
    (event: "saved"): void;
}>();

const authState = useAuthState();

const showAddVodModal = ref(false);
const isSavingVod = ref(false);
const addVodError = ref<string | null>(null);
const addVodSuccess = ref<string | null>(null);
const addVodForm = reactive({
    date: new Date(),
    link: "",
    title: "",
});
const addVodDuration = ref<Date | null>(null);
const addVodTags = ref<string[]>([]);
const addVodCustomTags = ref<string[]>([]);

const {
    isFetching: isFetchingMetadata,
    refetch: refetchMetadata,
    cancel: cancelMetadata,
} = useVodMetadataAutofill({
    form: addVodForm,
    duration: addVodDuration,
    error: addVodError,
    success: addVodSuccess,
    successMessage: "成功獲取影片資訊",
});

const addVodTagOptions = computed(() => {
    const uniqueTags = new Set(props.tagList ?? []);
    addVodCustomTags.value.forEach((tag) => {
        if (tag) {
            uniqueTags.add(tag);
        }
    });
    addVodTags.value.forEach((tag) => {
        if (tag) {
            uniqueTags.add(tag);
        }
    });
    return Array.from(uniqueTags).sort();
});

watch(showAddVodModal, (visible) => {
    if (!visible) {
        resetAddVodForm();
    }
});

function resetAddVodForm() {
    cancelMetadata();
    addVodForm.date = new Date();
    addVodForm.link = "";
    addVodForm.title = "";
    addVodTags.value = [];
    addVodCustomTags.value = [];
    addVodDuration.value = null;
    addVodError.value = null;
    addVodSuccess.value = null;
}

const searchTagsByPrefix = (search: string, option: unknown) => {
    if (!search) {
        return true;
    }
    const normalizedSearch = search.toLowerCase();
    const optionText = (() => {
        if (typeof option === "string" || typeof option === "number") {
            return option.toString();
        }
        if (option && typeof option === "object") {
            const candidate =
                (option as Record<string, unknown>).label ??
                (option as Record<string, unknown>).text ??
                (option as Record<string, unknown>).value;
            if (candidate == null) {
                return "";
            }
            if (
                typeof candidate === "string" ||
                typeof candidate === "number"
            ) {
                return candidate.toString();
            }
        }
        return "";
    })();

    return optionText.toLowerCase().startsWith(normalizedSearch);
};

const removeAddVodTag = (tag: string) => {
    addVodTags.value = addVodTags.value.filter((value) => value !== tag);
};

const handleCreateVodTag = (tag: string) => {
    const trimmed = tag.trim();
    if (!trimmed) {
        return;
    }

    if (!addVodTags.value.includes(trimmed)) {
        addVodTags.value = [...addVodTags.value, trimmed];
    }

    if (
        !addVodCustomTags.value.includes(trimmed) &&
        !props.tagList.includes(trimmed)
    ) {
        addVodCustomTags.value = [...addVodCustomTags.value, trimmed];
    }
};

const handleLinkRobotClick = () => refetchMetadata();

const openAddVodModal = () => {
    if (!authState.isAuthenticated) {
        return;
    }
    cancelMetadata();
    showAddVodModal.value = true;
};

const saveVod = async () => {
    if (isSavingVod.value || !authState.isAuthenticated) {
        return;
    }

    const token = localStorage.getItem("token");
    if (!token) {
        addVodError.value = "請先登入管理員帳號";
        return;
    }

    if (
        !addVodForm.date ||
        !addVodForm.link.trim() ||
        !addVodForm.title.trim() ||
        !addVodDuration.value
    ) {
        addVodError.value = "請填寫所有必填欄位";
        return;
    }

    const tags = Array.from(
        new Set(
            addVodTags.value
                .map((tag) => tag.trim())
                .filter((tag) => tag.length > 0),
        ),
    );

    const duration = timeDateToHMS(addVodDuration.value);

    const payload = {
        token,
        date: formatDate(addVodForm.date),
        link: normalizeVideoLink(addVodForm.link),
        title: addVodForm.title.trim(),
        duration,
        tags,
    };

    try {
        isSavingVod.value = true;
        addVodError.value = null;
        await api.post(`/api/video/insert`, payload);
        addVodSuccess.value = "新增成功";
        emit("saved");
        setTimeout(() => {
            showAddVodModal.value = false;
        }, 600);
    } catch (error) {
        console.error("Failed to insert VOD", error);
        addVodError.value = describeVodSaveError(error, "新增失敗，請稍後再試");
    } finally {
        isSavingVod.value = false;
    }
};

defineExpose({ open: openAddVodModal });
</script>

<template>
    <VaModal
        aria-label="新增直播紀錄"
        v-model="showAddVodModal"
        hide-default-actions
        close-button
        no-outside-dismiss
        :mobile-fullscreen="false"
        max-width="480px"
        class="vod-add-modal"
    >
        <div class="flex flex-col gap-4 p-3 sm:p-4 w-full min-w-0">
            <div class="text-lg font-semibold text-zinc-200">新增直播紀錄</div>
            <div class="flex items-end gap-2">
                <VaInput
                    v-model="addVodForm.link"
                    label="YouTube 連結代碼"
                    placeholder="例如：mCW9..."
                    color="info"
                    class="flex-1"
                    required
                />
                <VaButton
                    preset="secondary"
                    color="info"
                    aria-label="使用機器人填入連結"
                    :loading="isFetchingMetadata"
                    :disabled="isSavingVod || isFetchingMetadata"
                    @click="handleLinkRobotClick"
                >
                    <VaIcon>
                        <FaRobot />
                    </VaIcon>
                </VaButton>
            </div>
            <VaDateInput
                v-model="addVodForm.date"
                label="日期"
                color="info"
                :format-date="formatDate"
                :parse-date="parseDate"
                manual-input
                mode="auto"
            />
            <VaInput
                v-model="addVodForm.title"
                label="標題"
                color="info"
                required
            />
            <VaTimeInput
                v-model="addVodDuration"
                label="時長"
                role="group"
                color="info"
                :ampm="false"
                :hide-period-switch="true"
                :manual-input="true"
                view="seconds"
            />
            <VaSelect
                v-model="addVodTags"
                label="標籤"
                color="info"
                :options="addVodTagOptions"
                multiple
                clearable
                searchable
                allow-create
                @create-new="handleCreateVodTag"
                :search-fn="searchTagsByPrefix"
                placeholder="請選擇或輸入標籤"
            >
                <template #content>
                    <VaChip
                        v-for="chip in addVodTags"
                        :key="chip"
                        color="#90dc52"
                        outline
                        size="small"
                        class="mr-1 my-1"
                        closeable
                        @update:model-value="removeAddVodTag(chip)"
                    >
                        {{ chip }}
                    </VaChip>
                </template>
            </VaSelect>
            <p v-if="addVodError" class="text-sm text-red-400">
                {{ addVodError }}
            </p>
            <p v-if="addVodSuccess" class="text-sm text-emerald-400">
                {{ addVodSuccess }}
            </p>
            <div class="flex justify-end gap-2">
                <VaButton
                    preset="secondary"
                    :disabled="isSavingVod"
                    @click="showAddVodModal = false"
                >
                    取消
                </VaButton>
                <VaButton
                    color="info"
                    :loading="isSavingVod"
                    :disabled="isSavingVod || isFetchingMetadata"
                    @click="saveVod"
                >
                    儲存
                </VaButton>
            </div>
        </div>
    </VaModal>
</template>
