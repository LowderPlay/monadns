<script lang="ts">
	import { fade } from "svelte/transition";
	import CircleAlert from "@lucide/svelte/icons/circle-alert";
	import CircleCheck from "@lucide/svelte/icons/circle-check";
	import Info from "@lucide/svelte/icons/info";
	import { toast } from "./toast_state.svelte";
	const icons = { error: CircleAlert, success: CircleCheck, info: Info };
</script>

<div
	aria-live="polite"
	class="pointer-events-none fixed bottom-4 right-4 z-[100] grid gap-2 w-[min(24rem,calc(100%-2rem))]"
>
	{#each toast.toasts as t (t.id)}
		{const Icon = $derived(icons[t.type])}
		<div
			transition:fade={{ duration: 120 }}
			class="bg-popover text-popover-foreground flex items-center gap-3 p-4 border rounded-xl shadow-lg break-words"
		>
			<Icon
				class="size-4 shrink-0 {t.type === 'error'
					? 'text-destructive'
					: t.type === 'success'
						? 'text-emerald-500'
						: 'text-primary'}"
			/>
			<span class="min-w-0">{t.message}</span>
		</div>
	{/each}
</div>
