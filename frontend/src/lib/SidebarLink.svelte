<script lang="ts">
	import { Tooltip } from "bits-ui";
	import type { Snippet } from "svelte";
	import ExternalLink from "@lucide/svelte/icons/external-link";
	import { Button } from "$lib/components/ui/button";

	let {
		label,
		href,
		compact,
		current = false,
		external = false,
		onclick,
		children,
	}: {
		label: string;
		href: string;
		compact: boolean;
		current?: boolean;
		external?: boolean;
		onclick?: (event: MouseEvent) => void;
		children: Snippet;
	} = $props();
</script>

<Tooltip.Root disabled={!compact}>
	<Tooltip.Trigger {onclick}>
		{#snippet child({ props })}
			<Button
				{...props}
				variant="ghost"
				{href}
				target={external ? "_blank" : undefined}
				rel={external ? "noreferrer" : undefined}
				aria-label={label}
				aria-current={current ? "page" : undefined}
				class="h-10 w-full text-muted-foreground aria-[current=page]:bg-accent aria-[current=page]:text-primary {compact
					? 'justify-center px-0'
					: 'justify-start gap-3 px-3'}"
			>
				{@render children()}
				{#if !compact}
					{label}
					{#if external}<ExternalLink class="ml-auto size-3.5" />{/if}
				{/if}
			</Button>
		{/snippet}
	</Tooltip.Trigger>
	{#if compact}
		<Tooltip.Portal>
			<Tooltip.Content
				role="tooltip"
				side="right"
				sideOffset={12}
				class="z-50 rounded-md bg-foreground px-3 py-1.5 text-xs text-background shadow-md"
			>
				{label}
			</Tooltip.Content>
		</Tooltip.Portal>
	{/if}
</Tooltip.Root>
