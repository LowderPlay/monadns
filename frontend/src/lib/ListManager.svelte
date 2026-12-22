<script
	lang="ts"
	generics="T extends { id?: number; url: string; update_interval_seconds: number; last_updated: string | null; interface?: string | null; }"
>
	import { Input } from "$lib/components/ui/input";
	import * as Table from "$lib/components/ui/table";
	import PolicyPage from "./PolicyPage.svelte";
	import DeleteButton from "./DeleteButton.svelte";
	import type { Snippet } from "svelte";
	import { onMount, untrack } from "svelte";
	import { type AvailableGeoOptions, api } from "./api";
	import InterfaceSelect from "./InterfaceSelect.svelte";
	import { toast } from "./toast_state.svelte";
	import { createPolicyManager } from "./policyManager.svelte";
	import { Button } from "$lib/components/ui/button";
	import { NativeSelect } from "$lib/components/ui/native-select";
	import GripVertical from "@lucide/svelte/icons/grip-vertical";
	import ChevronUp from "@lucide/svelte/icons/chevron-up";
	import ChevronDown from "@lucide/svelte/icons/chevron-down";
	import RefreshCw from "@lucide/svelte/icons/refresh-cw";
	import * as Tabs from "$lib/components/ui/tabs";

	interface Props {
		title: string;
		addLabel: string;
		emptyMessage: string;
		fetchData: () => Promise<T[]>;
		addEntity: (entity: T) => Promise<unknown>;
		removeEntity: (id: number) => Promise<unknown>;
		syncEntity: (id: number) => Promise<unknown>;
		reorderEntities?: (ids: number[]) => Promise<unknown>;
		initialNewEntity: T;
		// Snippets for customization
		extraFields?: Snippet<[{ entity: T; useGeo: boolean }]>;
		extraHeaders?: Snippet;
		extraCells?: Snippet<[{ entity: T }]>;
		geoPrefix?: "geosite://" | "geoip://";
		showInterface?: boolean;
	}

	let {
		title,
		addLabel,
		emptyMessage,
		fetchData,
		addEntity,
		removeEntity,
		syncEntity,
		reorderEntities,
		initialNewEntity,
		extraFields,
		extraHeaders,
		extraCells,
		geoPrefix,
		showInterface = true,
	}: Props = $props();

	let newEntity = $state<T>(untrack(() => ({ ...initialNewEntity })));

	let geoOptions = $state<AvailableGeoOptions | null>(null);
	let useGeo = $state(false);
	let selectedGeo = $state("");

	const { view, saving, loadData, add, remove, updateInterface } = createPolicyManager<T>({
		title: () => title,
		key: itemKey,
		fetch: () => fetchData(),
		save: (item) => addEntity(item),
		afterLoad: async () => {
			if (geoPrefix) geoOptions = await api.getGeoOptions();
		},
	});

	onMount(loadData);

	let reordering = $state(false);
	async function addItem() {
		const url =
			useGeo && geoPrefix ? (selectedGeo ? geoPrefix + selectedGeo : "") : newEntity.url.trim();
		if (!url || view.adding) return;
		await add({ ...newEntity, url }, () => {
			selectedGeo = "";
			newEntity = { ...initialNewEntity };
			open = false;
			search = "";
		});
	}

	async function syncItem(id: number) {
		try {
			await syncEntity(id);
			toast.success("Sync complete");
			await loadData();
		} catch (e) {
			view.error = e instanceof Error ? e.message : String(e);
			toast.error("Sync failed: " + view.error);
		}
	}

	function itemKey(item: T) {
		return String(item.id ?? "");
	}

	function interfaceSelectId(item: T) {
		return `list_interface_${itemKey(item).replace(/[^a-zA-Z0-9_-]/g, "_")}`;
	}

	let search = $state("");
	let dragged = $state<number | null>(null);
	let target = $state<number | null>(null);
	let canMove = $derived(!!reorderEntities && !search && !view.loading && !reordering && !saving.size);

	function rowAt(event: PointerEvent) {
		const row = document
			.elementFromPoint(event.clientX, event.clientY)
			?.closest<HTMLElement>("[data-order]");
		return row ? Number(row.dataset.order) : null;
	}

	function cancelDrag() {
		dragged = null;
		target = null;
	}

	function drop(event: PointerEvent) {
		const from = dragged;
		const to = rowAt(event);
		cancelDrag();
		if (from !== null && to !== null) void moveItem(from, to);
	}

	async function moveItem(index: number, targetIndex: number) {
		if (!reorderEntities || !canMove || index === targetIndex) return;
		const newItems = [...view.items];
		if (targetIndex < 0 || targetIndex >= newItems.length) return;

		const [movedItem] = newItems.splice(index, 1);
		newItems.splice(targetIndex, 0, movedItem);

		try {
			reordering = true;
			const ids = newItems.map((item) => item.id!).filter((id) => id !== undefined);
			await reorderEntities(ids);
			await loadData();
			toast.success("Order updated");
		} catch (e) {
			toast.error("Failed to reorder: " + (e instanceof Error ? e.message : String(e)));
		} finally {
			reordering = false;
		}
	}

	function formatDate(dateStr: string | null) {
		if (!dateStr) return "Never";
		return new Date(dateStr).toLocaleString();
	}

	let open = $state(false);

	let filtered = $derived(
		view.items.filter((row) => row.url.toLowerCase().includes(search.trim().toLowerCase())),
	);
</script>

<PolicyPage
	{title}
	{addLabel}
	{emptyMessage}
	description={reorderEntities
		? "Drag lists or use the arrows to change priority. The first match wins."
		: "Sync GeoSite and GeoIP databases to use their categories in lists."}
	count={filtered.length}
	loading={view.loading}
	adding={view.adding}
	bind:error={view.error}
	bind:search
	bind:open
	submit={addItem}
>
	{#snippet fields()}
		{#if geoPrefix && geoOptions}
			<Tabs.Root value={useGeo ? "geo" : "url"} onValueChange={(v) => (useGeo = v === "geo")}>
				<Tabs.List class="w-full">
					<Tabs.Trigger value="url">Custom URL</Tabs.Trigger><Tabs.Trigger value="geo">
						Geo category
					</Tabs.Trigger>
				</Tabs.List>
			</Tabs.Root>
		{/if}
		{#if useGeo && geoPrefix && geoOptions}
			{const categories = $derived(geoPrefix === "geosite://" ? geoOptions.geosite : geoOptions.geoip)}
			<div class="field">
				<label for="category">Category</label>
				<NativeSelect id="category" required bind:value={selectedGeo}>
					<option value="" disabled>Select category</option>
					{#each categories as category}<option value={category}>{category}</option>{/each}
				</NativeSelect>
				{#if !categories.length}<p class="hint">Sync a matching geo source first.</p>{/if}
			</div>
		{:else}
			<label class="field">
				Source URL<Input
					type="url"
					required
					bind:value={newEntity.url}
					placeholder="https://example.org/list.txt"
				/>
			</label>
		{/if}
		{#if showInterface}
			<InterfaceSelect
				config={view.config}
				value={newEntity.interface ?? null}
				onchange={(v) => {
					newEntity.interface = v;
				}}
			/>
		{/if}
		<label class="field">
			Update interval (seconds)<Input
				required
				type="number"
				min="1"
				bind:value={newEntity.update_interval_seconds}
			/>
		</label>
		{@render extraFields?.({ entity: newEntity, useGeo })}
	{/snippet}
	{#snippet headers()}
		<Table.Head>#</Table.Head><Table.Head>Source</Table.Head>
		{#if showInterface}<Table.Head>Interface</Table.Head>{/if}
		{@render extraHeaders?.()}
		<Table.Head>Last updated</Table.Head><Table.Head>Interval</Table.Head><Table.Head
			class="text-right"
		>
			Actions
		</Table.Head>
	{/snippet}
	{#snippet rows()}
		{#each filtered as item, i (item.id)}
			<Table.Row
				data-order={i}
				class={dragged === i
					? "opacity-50"
					: target === i
						? "bg-accent ring-1 ring-inset ring-primary"
						: ""}
			>
				<Table.Cell>
					<div class="flex items-center gap-2">
						{#if reorderEntities && !search}
							<Button
								size="icon"
								variant="ghost"
								title="Drag to reorder"
								aria-label="Drag {item.url} to reorder"
								class="touch-none cursor-grab active:cursor-grabbing text-muted-foreground"
								disabled={!canMove || view.items.length < 2}
								onpointerdown={(e) => {
									if (e.button !== 0 || !e.isPrimary) return;
									e.currentTarget.setPointerCapture(e.pointerId);
									dragged = i;
								}}
								onpointermove={(e) => {
									if (dragged !== i || !e.isPrimary) return;
									target = rowAt(e);
									if (e.clientY < 48 || e.clientY > window.innerHeight - 48)
										window.scrollBy(0, e.clientY < 48 ? -18 : 18);
								}}
								onpointerup={drop}
								onlostpointercapture={cancelDrag}
								onpointercancel={cancelDrag}
								onkeydown={(e) => {
									if (e.key === "Escape") cancelDrag();
								}}
							>
								<GripVertical />
							</Button>
							<div class="flex flex-col">
								<Button
									size="icon-xs"
									variant="ghost"
									aria-label="Move up"
									disabled={!i || reordering || !!saving.size}
									onclick={() => moveItem(i, i - 1)}
								>
									<ChevronUp />
								</Button>
								<Button
									size="icon-xs"
									variant="ghost"
									aria-label="Move down"
									disabled={i === view.items.length - 1 || reordering || !!saving.size}
									onclick={() => moveItem(i, i + 1)}
								>
									<ChevronDown />
								</Button>
							</div>
						{/if}
						{item.id}
					</div>
				</Table.Cell>
				<Table.Cell class="max-w-60 min-w-36 whitespace-normal break-all">{item.url}</Table.Cell>
				{#if showInterface}
					<Table.Cell>
						<InterfaceSelect
							config={view.config}
							id={interfaceSelectId(item)}
							value={item.interface ?? null}
							onchange={(val) => updateInterface(item, val)}
							showLabel={false}
							compact
							disabled={reordering || saving.has(itemKey(item))}
						/>
					</Table.Cell>
				{/if}
				{@render extraCells?.({ entity: item })}
				<Table.Cell class="whitespace-normal min-w-32 text-muted-foreground">
					{formatDate(item.last_updated)}
				</Table.Cell>
				<Table.Cell>{item.update_interval_seconds}s</Table.Cell>
				<Table.Cell class="text-right">
					<Button
						size="icon"
						variant="ghost"
						title="Sync"
						aria-label="Sync {item.url}"
						onclick={() => syncItem(item.id!)}
					>
						<RefreshCw />
					</Button>
					<DeleteButton name={item.url} remove={() => remove(() => removeEntity(item.id!))} />
				</Table.Cell>
			</Table.Row>
		{/each}
	{/snippet}
</PolicyPage>
