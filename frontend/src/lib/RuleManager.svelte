<script
	lang="ts"
	generics="K extends string, T extends Record<K, string> & { interface: string | null; enabled?: boolean; }"
>
	import { Switch } from "$lib/components/ui/switch";
	import { Input } from "$lib/components/ui/input";
	import * as Table from "$lib/components/ui/table";
	import PolicyPage from "./PolicyPage.svelte";
	import DeleteButton from "./DeleteButton.svelte";
	import type { Snippet } from "svelte";
	import { onMount, untrack } from "svelte";
	import InterfaceSelect from "./InterfaceSelect.svelte";
	import { createPolicyManager } from "./policyManager.svelte";

	interface Props {
		title: string;
		addLabel: string;
		emptyMessage: string;
		fetchData: () => Promise<T[]>;
		addEntity: (entity: T) => Promise<unknown>;
		removeEntity: (id: string) => Promise<unknown>;
		initialNewEntity: T;
		idField: K;
		idLabel: string;
		// Snippets for customization
		extraFields?: Snippet<[{ entity: T }]>;
		extraHeaders?: Snippet;
		extraCells?: Snippet<[{ entity: T }]>;
	}

	let {
		title,
		addLabel,
		emptyMessage,
		fetchData,
		addEntity,
		removeEntity,
		initialNewEntity,
		idField,
		idLabel,
		extraFields,
		extraHeaders,
		extraCells,
	}: Props = $props();

	let newEntity = $state<T>(untrack(() => ({ ...initialNewEntity })));

	const { view, saving, loadData, add, remove, updateInterface, update } = createPolicyManager<T>({
		title: () => title,
		key: itemKey,
		fetch: () => fetchData(),
		save: (item) => addEntity(item),
	});

	onMount(loadData);

	async function addItem() {
		if (!newEntity[idField]) return;
		await add(newEntity, () => {
			newEntity = { ...initialNewEntity };
			open = false;
			search = "";
		});
	}

	function itemKey(item: T) {
		return String(item[idField] ?? "");
	}

	function interfaceSelectId(item: T) {
		return `interface_${itemKey(item).replace(/[^a-zA-Z0-9_-]/g, "_")}`;
	}

	let open = $state(false);
	let search = $state("");
	let filtered = $derived(
		view.items.filter((row) => itemKey(row).toLowerCase().includes(search.trim().toLowerCase())),
	);
</script>

<PolicyPage
	{title}
	{addLabel}
	{emptyMessage}
	description={idField === "domain"
		? "Route matching domains through a specific interface."
		: "Route IP addresses and subnets through a specific interface."}
	count={filtered.length}
	loading={view.loading}
	adding={view.adding}
	bind:error={view.error}
	bind:search
	bind:open
	submit={addItem}
>
	{#snippet fields()}
		<label class="field">
			{idLabel}
			<Input
				required
				bind:value={newEntity[idField]}
				placeholder={idField === "domain" ? "example.org" : "192.0.2.0/24"}
			/>
		</label>
		<InterfaceSelect
			config={view.config}
			value={newEntity.interface}
			onchange={(val) => {
				newEntity.interface = val;
			}}
		/>
		{@render extraFields?.({ entity: newEntity })}
	{/snippet}
	{#snippet headers()}
		<Table.Head>Enabled</Table.Head><Table.Head>{idLabel}</Table.Head><Table.Head>Interface</Table.Head>
		{@render extraHeaders?.()}
		<Table.Head class="text-right">Actions</Table.Head>
	{/snippet}
	{#snippet rows()}
		{#each filtered as item (itemKey(item))}
			<Table.Row>
				<Table.Cell>
					<Switch
						aria-label="Enable {itemKey(item)}"
						checked={item.enabled ?? true}
						disabled={saving.has(itemKey(item))}
						onCheckedChange={(enabled) =>
							update(item, { ...item, enabled }, enabled ? "enabled" : "disabled")}
					/>
				</Table.Cell>
				<Table.Cell
					class="font-mono {item.enabled === false ? 'text-muted-foreground line-through' : ''}"
				>
					{itemKey(item)}
				</Table.Cell>
				<Table.Cell>
					<InterfaceSelect
						config={view.config}
						id={interfaceSelectId(item)}
						value={item.interface}
						onchange={(val) => updateInterface(item, val)}
						showLabel={false}
						compact
						disabled={saving.has(itemKey(item))}
					/>
				</Table.Cell>
				{@render extraCells?.({ entity: item })}
				<Table.Cell class="text-right">
					<DeleteButton name={itemKey(item)} remove={() => remove(() => removeEntity(itemKey(item)))} />
				</Table.Cell>
			</Table.Row>
		{/each}
	{/snippet}
</PolicyPage>
