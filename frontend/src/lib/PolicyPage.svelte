<script lang="ts">
	import type { Snippet } from "svelte";
	import Inbox from "@lucide/svelte/icons/inbox";
	import Plus from "@lucide/svelte/icons/plus";
	import Search from "@lucide/svelte/icons/search";
	import X from "@lucide/svelte/icons/x";
	import { Button, buttonVariants } from "$lib/components/ui/button";
	import { Card } from "$lib/components/ui/card";
	import { Input } from "$lib/components/ui/input";
	import * as Dialog from "$lib/components/ui/dialog";
	import * as Table from "$lib/components/ui/table";

	let {
		title,
		description,
		addLabel,
		emptyMessage,
		count,
		loading,
		adding,
		error = $bindable(),
		search = $bindable(),
		open = $bindable(),
		submit,
		fields,
		headers,
		rows,
	}: {
		title: string;
		description: string;
		addLabel: string;
		emptyMessage: string;
		count: number;
		loading: boolean;
		adding: boolean;
		error: string | null;
		search: string;
		open: boolean;
		submit: () => Promise<void>;
		fields: Snippet;
		headers: Snippet;
		rows: Snippet;
	} = $props();
</script>

<div class="space-y-6">
	<div class="page-heading">
		<div>
			<h1>{title}s</h1>
			<p class="mt-1 text-muted-foreground">{description}</p>
		</div>
		<Dialog.Root bind:open>
			<Dialog.Trigger disabled={loading} class={buttonVariants({ size: "lg", class: "px-4" })}>
				<Plus class="size-4" />{addLabel}
			</Dialog.Trigger>
			<Dialog.Content class="sm:max-w-md p-6 max-h-[90dvh] overflow-y-auto">
				<Dialog.Header>
					<Dialog.Title>{addLabel}</Dialog.Title>
					<Dialog.Description>{description}</Dialog.Description>
				</Dialog.Header>
				<form
					class="space-y-5"
					onsubmit={(e) => {
						e.preventDefault();
						void submit();
					}}
				>
					{@render fields()}
					{#if error}<p role="alert" class="text-destructive break-words">{error}</p>{/if}
					<div class="flex justify-end gap-2">
						<Button variant="outline" onclick={() => (open = false)}>Cancel</Button>
						<Button type="submit" disabled={adding}>{adding ? "Adding…" : addLabel}</Button>
					</div>
				</form>
			</Dialog.Content>
		</Dialog.Root>
	</div>
	{#if error && !open}
		<div
			role="alert"
			class="flex items-center justify-between p-3 bg-destructive/10 text-destructive rounded-lg"
		>
			{error}<Button
				variant="ghost"
				size="icon"
				aria-label="Dismiss error"
				onclick={() => (error = null)}
			>
				<X />
			</Button>
		</div>
	{/if}
	<Card class="py-0 gap-0 ring-border">
		<div class="flex items-center gap-3 justify-between p-4 border-b">
			<div class="relative w-full max-w-sm">
				<Search class="absolute left-3 top-3 size-4 text-muted-foreground" />
				<Input
					class="pl-9"
					type="search"
					aria-label="Search {title}s"
					placeholder="Search {title.toLowerCase()}s…"
					bind:value={search}
				/>
			</div>
			<span class="hint whitespace-nowrap">{count} {count === 1 ? "entry" : "entries"}</span>
		</div>
		{#if count}
			<Table.Root>
				<Table.Header><Table.Row>{@render headers()}</Table.Row></Table.Header>
				<Table.Body>{@render rows()}</Table.Body>
			</Table.Root>
		{:else}
			<div
				class="grid justify-items-center text-muted-foreground py-16 gap-3 text-center px-4"
				role="status"
			>
				<Inbox class="size-7" />
				{loading ? "Loading…" : search ? "No matching entries." : emptyMessage}
			</div>
		{/if}
	</Card>
</div>
