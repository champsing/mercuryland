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
            class="mt-2 text-4xl font-bold tracking-wide text-emerald-300"
            aria-label="目前餘額"
        >
            {{ coin.toLocaleString() }}
        </p>
        <ul
            class="mt-4 list-disc space-y-1.5 pl-5 text-sm leading-relaxed text-zinc-400"
        >
            <li>每則聊天訊息 1 幣（贊助者 2 幣）</li>
            <li>每日首訊 10 幣（贊助者 20 幣）</li>
            <li>每日上限 50 幣（贊助者 100 幣）</li>
            <li>加倍卡 50–6400 幣</li>
            <li>加班台 1000 幣／小時</li>
        </ul>
        <p class="mt-4 text-xs leading-relaxed text-zinc-500">
            在 YouTube 直播聊天室留言即可賺幣，並可在 Discord 使用
            <span class="font-mono">/purchase</span>
            指令花幣。
        </p>
    </section>
</template>
