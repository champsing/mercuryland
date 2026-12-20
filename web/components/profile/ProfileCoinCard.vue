<script setup lang="ts">
defineProps<{ coin: number }>();
</script>

<template>
    <section
        class="flex flex-col rounded-2xl border border-white/10 bg-white/5 p-6 text-slate-100"
        aria-label="水星幣"
    >
        <h2 class="text-lg font-semibold">水星幣</h2>
        <p
            class="mt-2 text-4xl font-bold tabular-nums tracking-wide text-[#5bc6a1]"
            aria-label="目前餘額"
        >
            {{ coin.toLocaleString() }}
        </p>
        <ul class="mt-4 space-y-1.5">
            <li
                class="flex items-center justify-between gap-3 rounded-xl border border-zinc-700/40 bg-zinc-800/40 px-3 py-2"
            >
                <span class="text-sm text-zinc-300">每則聊天訊息</span>
                <span class="flex flex-wrap items-baseline justify-end gap-x-2">
                    <span class="text-sm font-medium text-zinc-200">
                        <span class="text-[#5bc6a1] tabular-nums">1</span> 幣
                    </span>
                    <span class="text-xs text-zinc-500">贊助者 2 幣</span>
                </span>
            </li>
            <li
                class="flex items-center justify-between gap-3 rounded-xl border border-zinc-700/40 bg-zinc-800/40 px-3 py-2"
            >
                <span class="text-sm text-zinc-300">每日首訊</span>
                <span class="flex flex-wrap items-baseline justify-end gap-x-2">
                    <span class="text-sm font-medium text-zinc-200">
                        <span class="text-[#5bc6a1] tabular-nums">10</span> 幣
                    </span>
                    <span class="text-xs text-zinc-500">贊助者 20 幣</span>
                </span>
            </li>
            <li
                class="flex items-center justify-between gap-3 rounded-xl border border-zinc-700/40 bg-zinc-800/40 px-3 py-2"
            >
                <span class="text-sm text-zinc-300">每日上限</span>
                <span class="flex flex-wrap items-baseline justify-end gap-x-2">
                    <span class="text-sm font-medium text-zinc-200">
                        <span class="text-[#5bc6a1] tabular-nums">50</span> 幣
                    </span>
                    <span class="text-xs text-zinc-500">贊助者 100 幣</span>
                </span>
            </li>
            <li
                class="flex items-center justify-between gap-3 rounded-xl border border-zinc-700/40 bg-zinc-800/40 px-3 py-2"
            >
                <span class="text-sm text-zinc-300">加倍卡</span>
                <span class="text-sm font-medium text-zinc-200">
                    <span class="text-[#5bc6a1] tabular-nums">50–6400</span> 幣
                </span>
            </li>
            <li
                class="flex items-center justify-between gap-3 rounded-xl border border-zinc-700/40 bg-zinc-800/40 px-3 py-2"
            >
                <span class="text-sm text-zinc-300">加班台</span>
                <span class="text-sm font-medium text-zinc-200">
                    <span class="text-[#5bc6a1] tabular-nums">1000</span>
                    幣／小時
                </span>
            </li>
        </ul>
        <p class="mt-4 text-xs leading-relaxed text-zinc-500">
            在 YouTube 直播聊天室留言即可賺幣，並可在 Discord 使用
            <span class="font-mono">/purchase</span>
            指令花幣。
        </p>
    </section>
</template>
